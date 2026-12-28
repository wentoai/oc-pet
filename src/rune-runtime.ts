/**
 * Rune 桌宠运行时（rune-pet.exe + 动画素材）的下载、校验、解压与缓存。
 *
 * npm 包只携带插件代码与轻量素材；Rune 可执行文件和 hundreds MB 的动画 WebP
 * 作为 GitHub Release 附件发布，首次启动时下载到 `ocPetDataRoot()/runtime/<version>/`，
 * 后续启动直接复用缓存。
 */
import { createHash } from 'node:crypto';
import { createWriteStream, existsSync } from 'node:fs';
import { mkdir, open, readFile, rename, rm, stat, writeFile } from 'node:fs/promises';
import { dirname, join, resolve, sep } from 'node:path';
import { Readable, Transform } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import yauzl from 'yauzl';
import { ocPetDataRoot } from './dsh/host/dsh-home.ts';
import { PACKAGE_ROOT } from './dsh/host/paths.ts';

/** 与宿主 FileLogger 兼容的最小日志接口。 */
export interface RuntimeLogger {
  info?: (message: string) => void;
  warn?: (message: string) => void;
  error?: (message: string) => void;
  debug?: (message: string) => void;
}

/** runtime.json 的形状：由发布工作流在 npm publish 前写入实际校验值。 */
export interface RuntimeManifest {
  version: string;
  asset: string;
  url: string;
  sha256: string;
  size?: number;
}

/** 解压后的 Rune 运行时路径。 */
export interface RuneRuntimePaths {
  version: string;
  runtimeDir: string;
  exePath: string;
  assetsDir: string;
  soundDir: string;
}

const SUPPORTED_PLATFORM = 'win32';
const SUPPORTED_ARCH = 'x64';
const DOWNLOAD_TIMEOUT_MS = 30 * 60 * 1000;
const LOCK_STALE_MS = 15 * 60 * 1000;
const LOCK_WAIT_TIMEOUT_MS = 20 * 60 * 1000;
const MANIFEST_FILE = join(PACKAGE_ROOT, 'runtime.json');

const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

/** 运行时缓存根：可用 OC_PET_RUNTIME_DIR 覆盖（例如指向预置离线目录）。 */
export function runtimeRootDir(): string {
  const override = process.env.OC_PET_RUNTIME_DIR?.trim();
  return override ? resolve(override) : join(ocPetDataRoot(), 'runtime');
}

/** 指定版本的运行时路径。 */
export function runtimePathsFor(version: string): RuneRuntimePaths {
  const runtimeDir = join(runtimeRootDir(), version);
  const assetsDir = join(runtimeDir, 'assets', 'rune-anim');
  return {
    version,
    runtimeDir,
    exePath: join(runtimeDir, 'rune-pet.exe'),
    assetsDir,
    soundDir: join(runtimeDir, 'assets', 'sound'),
  };
}

/** 判断指定版本的运行时是否已经完整落盘。 */
export function isRuntimeReady(version: string): boolean {
  const paths = runtimePathsFor(version);
  return (
    existsSync(paths.exePath) &&
    existsSync(join(paths.assetsDir, '待机呼吸休闲.webp')) &&
    existsSync(join(paths.soundDir, 'click-duck.wav'))
  );
}

/** 进程是否支持当前 Rune 运行时（第一阶段仅 Windows x64）。 */
export function isRuntimePlatformSupported(
  platform: NodeJS.Platform = process.platform,
  arch: string = process.arch,
): boolean {
  return platform === SUPPORTED_PLATFORM && arch === SUPPORTED_ARCH;
}

/** 读取并规范化运行时清单；环境变量可用于镜像/测试覆盖。 */
export async function readRuntimeManifest(): Promise<RuntimeManifest> {
  let raw: string;
  try {
    raw = await readFile(MANIFEST_FILE, 'utf8');
  } catch (error) {
    throw new Error(`读取 runtime.json 失败：${error instanceof Error ? error.message : String(error)}`);
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch (error) {
    throw new Error(`runtime.json 不是合法 JSON：${error instanceof Error ? error.message : String(error)}`);
  }
  const obj = (parsed ?? {}) as Record<string, unknown>;
  const manifest: RuntimeManifest = {
    version: String(obj.version ?? '').trim(),
    asset: String(obj.asset ?? '').trim(),
    url: String(obj.url ?? '').trim(),
    sha256: String(obj.sha256 ?? '').trim(),
    size: Number.isFinite(Number(obj.size)) ? Number(obj.size) : undefined,
  };
  if (process.env.OC_PET_RUNTIME_VERSION?.trim()) manifest.version = process.env.OC_PET_RUNTIME_VERSION.trim();
  const mirror = process.env.OC_PET_RUNTIME_MIRROR?.trim();
  if (mirror && manifest.asset) {
    manifest.url = `${mirror.replace(/\/+$/, '')}/${manifest.asset}`;
  }
  if (process.env.OC_PET_RUNTIME_URL?.trim()) manifest.url = process.env.OC_PET_RUNTIME_URL.trim();
  if (process.env.OC_PET_RUNTIME_SHA256?.trim()) manifest.sha256 = process.env.OC_PET_RUNTIME_SHA256.trim();
  if (!manifest.version || !manifest.asset || !manifest.url) {
    throw new Error('runtime.json 缺少 version / asset / url');
  }
  return manifest;
}

async function acquireLock(lockPath: string, log?: RuntimeLogger): Promise<() => Promise<void>> {
  await mkdir(dirname(lockPath), { recursive: true });
  const deadline = Date.now() + LOCK_WAIT_TIMEOUT_MS;
  let waitedLogged = false;
  for (;;) {
    try {
      const handle = await open(lockPath, 'wx');
      await handle.writeFile(`${process.pid} ${new Date().toISOString()}\n`, 'utf8');
      await handle.close();
      return async () => {
        await rm(lockPath, { force: true }).catch(() => {});
      };
    } catch (error) {
      const code = (error as NodeJS.ErrnoException).code;
      if (code !== 'EEXIST') throw error;
      try {
        const st = await stat(lockPath);
        if (Date.now() - st.mtimeMs > LOCK_STALE_MS) {
          await rm(lockPath, { force: true });
          continue;
        }
      } catch {
        // 锁刚好消失：下一轮重试
        continue;
      }
      if (Date.now() > deadline) throw new Error('等待其他进程下载 Rune 运行时超时');
      if (!waitedLogged) {
        waitedLogged = true;
        log?.info?.('[oc-pet] 另一个进程正在准备 Rune 运行时，等待其完成…');
      }
      await sleep(1000);
    }
  }
}

async function downloadRuntimeZip(
  manifest: RuntimeManifest,
  url: string,
  tempFile: string,
  log?: RuntimeLogger,
): Promise<void> {
  const expected = manifest.sha256.toLowerCase();
  if (!/^[0-9a-f]{64}$/.test(expected)) {
    throw new Error(
      'runtime.json 缺少有效的 sha256 校验值（请使用正式 Release 发布的包，或设置 OC_PET_RUNTIME_SHA256）',
    );
  }
  const sizeText = manifest.size && manifest.size > 0 ? `，约 ${(manifest.size / 1024 / 1024).toFixed(0)} MB` : '';
  log?.info?.(`[oc-pet] 首次运行：正在下载 Rune 桌面宠物运行时 v${manifest.version}${sizeText}…`);
  const started = Date.now();
  let response: Response;
  try {
    response = await fetch(url, {
      redirect: 'follow',
      headers: { 'user-agent': 'oc-pet-runtime' },
      signal: AbortSignal.timeout(DOWNLOAD_TIMEOUT_MS),
    });
  } catch (error) {
    throw new Error(`下载 Rune 运行时失败：${error instanceof Error ? error.message : String(error)}`);
  }
  if (!response.ok || !response.body) {
    throw new Error(`下载 Rune 运行时失败：HTTP ${response.status}（${url}）`);
  }
  const total = Number(response.headers.get('content-length')) || manifest.size || 0;
  const hash = createHash('sha256');
  let downloaded = 0;
  let lastReported = -1;
  let lastBytes = 0;
  const report = (force = false): void => {
    if (!log?.info) return;
    const elapsed = Math.max(0.1, (Date.now() - started) / 1000);
    const speed = downloaded / 1024 / 1024 / elapsed;
    let shouldLog = force;
    let progress = '';
    if (total > 0) {
      const pct = Math.min(100, Math.floor((downloaded / total) * 100));
      if (pct >= lastReported + 10) {
        lastReported = pct;
        shouldLog = true;
      }
      progress = ` ${pct}%`;
    } else if (downloaded - lastBytes >= 32 * 1024 * 1024) {
      lastBytes = downloaded;
      shouldLog = true;
    }
    if (shouldLog) {
      log.info(
        `[oc-pet] Rune 运行时下载${progress}（${(downloaded / 1024 / 1024).toFixed(1)} MB` +
          `${total > 0 ? ` / ${(total / 1024 / 1024).toFixed(1)} MB` : ''}，${speed.toFixed(1)} MB/s）`,
      );
    }
  };
  const meter = new Transform({
    transform(chunk, _encoding, callback) {
      const buffer = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
      hash.update(buffer);
      downloaded += buffer.length;
      report();
      callback(null, buffer);
    },
  });
  try {
    await pipeline(Readable.fromWeb(response.body as never), meter, createWriteStream(tempFile));
  } catch (error) {
    throw new Error(`下载 Rune 运行时中断：${error instanceof Error ? error.message : String(error)}`);
  }
  report(true);
  const actual = hash.digest('hex').toLowerCase();
  if (actual !== expected) {
    throw new Error(`Rune 运行时校验失败：期望 ${expected}，实际 ${actual}`);
  }
  log?.info?.(
    `[oc-pet] Rune 运行时下载完成：${(downloaded / 1024 / 1024).toFixed(1)} MB，` +
      `用时 ${((Date.now() - started) / 1000).toFixed(1)}s`,
  );
}

function extractZip(zipPath: string, destDir: string): Promise<void> {
  const base = resolve(destDir);
  return new Promise((resolvePromise, reject) => {
    yauzl.open(zipPath, { lazyEntries: true, autoClose: true, decodeStrings: true }, (openError, zip) => {
      if (openError || !zip) {
        reject(openError ?? new Error('无法打开运行时压缩包'));
        return;
      }
      let settled = false;
      const fail = (error: unknown): void => {
        if (settled) return;
        settled = true;
        try {
          zip.close();
        } catch {
          // ignore
        }
        reject(error instanceof Error ? error : new Error(String(error)));
      };
      zip.on('error', fail);
      zip.on('end', () => {
        if (settled) return;
        settled = true;
        resolvePromise();
      });
      zip.on('entry', (entry) => {
        void (async () => {
          const name = entry.fileName.replace(/\\/g, '/');
          if (name.endsWith('/')) {
            zip.readEntry();
            return;
          }
          const target = resolve(base, name);
          if (target !== base && !target.startsWith(base + sep)) {
            throw new Error(`运行时压缩包包含非法路径：${entry.fileName}`);
          }
          const mode = (entry.externalFileAttributes >>> 16) & 0o170000;
          if (mode === 0o120000) {
            throw new Error(`运行时压缩包不允许符号链接：${entry.fileName}`);
          }
          await mkdir(dirname(target), { recursive: true });
          const stream = await new Promise<NodeJS.ReadableStream>((res, rej) => {
            zip.openReadStream(entry, (streamError, readStream) => {
              if (streamError || !readStream) rej(streamError ?? new Error(`无法读取压缩条目：${entry.fileName}`));
              else res(readStream);
            });
          });
          await pipeline(stream, createWriteStream(target));
          zip.readEntry();
        })().catch(fail);
      });
      zip.readEntry();
    });
  });
}

/**
 * 确保 Rune 桌宠运行时可用：命中缓存直接返回，否则加锁下载、校验并原子解压。
 */
export async function ensureRuneRuntime(log?: RuntimeLogger): Promise<RuneRuntimePaths> {
  if (!isRuntimePlatformSupported()) {
    throw new Error(
      `当前平台 ${process.platform}/${process.arch} 暂不支持 Rune 桌宠（目前仅支持 Windows x64）`,
    );
  }
  const manifest = await readRuntimeManifest();
  const paths = runtimePathsFor(manifest.version);
  if (isRuntimeReady(manifest.version)) return paths;

  const root = runtimeRootDir();
  await mkdir(root, { recursive: true });
  const release = await acquireLock(join(root, `.${manifest.version}.lock`), log);
  try {
    // 等锁期间可能已被另一个进程准备好
    if (isRuntimeReady(manifest.version)) return paths;
    if (!manifest.sha256) {
      throw new Error(
        'runtime.json 缺少 sha256 校验值（请使用正式 Release 发布的 npm 包，或设置 OC_PET_RUNTIME_SHA256）',
      );
    }
    const tempZip = join(root, `.${manifest.asset}.${process.pid}.part`);
    const tempDir = join(root, `.extract-${manifest.version}-${process.pid}-${Date.now()}`);
    try {
      await downloadRuntimeZip(manifest, manifest.url, tempZip, log);
      await mkdir(tempDir, { recursive: true });
      await extractZip(tempZip, tempDir);
      if (!existsSync(join(tempDir, 'rune-pet.exe'))) {
        throw new Error('运行时压缩包缺少 rune-pet.exe');
      }
      if (!existsSync(join(tempDir, 'assets', 'rune-anim'))) {
        throw new Error('运行时压缩包缺少 assets/rune-anim');
      }
      if (!existsSync(join(tempDir, 'assets', 'sound', 'click-duck.wav'))) {
        throw new Error('运行时压缩包缺少 assets/sound/click-duck.wav');
      }
      await rm(paths.runtimeDir, { recursive: true, force: true });
      await rename(tempDir, paths.runtimeDir);
      await writeFile(join(paths.runtimeDir, '.ready'), `${manifest.version} ${manifest.sha256}\n`, 'utf8');
      log?.info?.(`[oc-pet] Rune 桌面宠物运行时已就绪：v${manifest.version} → ${paths.runtimeDir}`);
      return paths;
    } finally {
      await rm(tempZip, { force: true }).catch(() => {});
      await rm(tempDir, { recursive: true, force: true }).catch(() => {});
    }
  } finally {
    await release();
  }
}

/** 供测试/诊断使用：返回当前缓存状态与清单。 */
export async function runtimeStatus(): Promise<{ manifest: RuntimeManifest; ready: boolean; paths: RuneRuntimePaths }> {
  const manifest = await readRuntimeManifest();
  const paths = runtimePathsFor(manifest.version);
  return { manifest, ready: isRuntimeReady(manifest.version), paths };
}
