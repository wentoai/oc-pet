#!/usr/bin/env node
/**
 * 把 assets/webm/*.webm 转成 Rune 流式动画解码所需的 assets/rune-anim/*.webp。
 *
 * Rune 原生桌面端不能直接播放 VP9-alpha WebM（Windows Media Foundation 不保留 alpha），
 * 而上游 dsh-pet 的 webm 源素材仅约 55 MB；转换产物（约数百 MB）属于可再生产物，
 * 不提交到 git（见 .gitignore），克隆后按需运行本脚本生成，发布包再打包产物。
 *
 * 依赖：PATH 中的 ffmpeg（需带 libvpx-vp9 与 libwebp_anim 编码器）。
 * 用法：
 *   node scripts/build-rune-anim.mjs            # 仅转换缺失/过期的文件（增量）
 *   node scripts/build-rune-anim.mjs --force    # 全部重新转换
 *   node scripts/build-rune-anim.mjs --quality 70 --scale 480:270
 */
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, renameSync, rmSync, statSync } from 'node:fs';
import { cpus } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(fileURLToPath(new URL('..', import.meta.url)));
const SRC_DIR = join(ROOT, 'assets', 'webm');
const OUT_DIR = join(ROOT, 'assets', 'rune-anim');

function parseArgs(argv) {
  const options = { force: false, quality: '80', scale: '', concurrency: 0 };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--force') options.force = true;
    else if (arg === '--quality') options.quality = argv[++i] ?? options.quality;
    else if (arg === '--scale') options.scale = argv[++i] ?? '';
    else if (arg === '--concurrency') options.concurrency = Number(argv[++i] ?? 0);
    else if (arg === '--help' || arg === '-h') {
      console.log('用法: node scripts/build-rune-anim.mjs [--force] [--quality 80] [--scale 640:360] [--concurrency 4]');
      process.exit(0);
    } else {
      console.error(`[build:rune-anim] 未知参数：${arg}`);
      process.exit(2);
    }
  }
  if (!/^\d+(?:\.\d+)?$/.test(options.quality) || Number(options.quality) > 100) {
    console.error(`[build:rune-anim] quality 需在 0..100：${options.quality}`);
    process.exit(2);
  }
  if (options.scale && !/^\d+:\d+$/.test(options.scale)) {
    console.error(`[build:rune-anim] scale 需形如 640:360：${options.scale}`);
    process.exit(2);
  }
  if (!Number.isFinite(options.concurrency) || options.concurrency <= 0) {
    options.concurrency = Math.max(1, Math.min(6, Math.floor(cpus().length / 2) || 1));
  }
  return options;
}

function run(command, args) {
  return new Promise((resolvePromise, reject) => {
    const child = spawn(command, args, { stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true });
    let stderr = '';
    child.stderr.on('data', (chunk) => {
      stderr += String(chunk);
    });
    child.once('error', reject);
    child.once('close', (code) => {
      if (code === 0) resolvePromise();
      else reject(new Error(`${command} 退出码 ${code}\n${stderr.trim()}`));
    });
  });
}

function needsBuild(srcFile, outFile) {
  try {
    return statSync(outFile).mtimeMs < statSync(srcFile).mtimeMs || statSync(outFile).size === 0;
  } catch {
    return true;
  }
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  if (!existsSync(SRC_DIR)) {
    console.error(`[build:rune-anim] 找不到源素材目录：${SRC_DIR}`);
    process.exit(1);
  }
  try {
    await run('ffmpeg', ['-hide_banner', '-version']);
  } catch {
    console.error('[build:rune-anim] 未找到可用的 ffmpeg（需带 libvpx-vp9 与 libwebp_anim）');
    process.exit(1);
  }
  const sources = readdirSync(SRC_DIR)
    .filter((name) => name.toLowerCase().endsWith('.webm'))
    .sort();
  if (sources.length === 0) {
    console.error(`[build:rune-anim] ${SRC_DIR} 下没有 .webm 文件`);
    process.exit(1);
  }
  mkdirSync(OUT_DIR, { recursive: true });

  const jobs = [];
  for (const name of sources) {
    const srcFile = join(SRC_DIR, name);
    const base = name.slice(0, -'.webm'.length);
    const outFile = join(OUT_DIR, `${base}.webp`);
    if (!options.force && !needsBuild(srcFile, outFile)) continue;
    jobs.push({ name, srcFile, outFile });
  }
  if (jobs.length === 0) {
    console.log(`[build:rune-anim] 已是最新（${sources.length} 个动画，目录 ${OUT_DIR}）`);
    return;
  }

  console.log(
    `[build:rune-anim] 转换 ${jobs.length}/${sources.length} 个动画 → ${OUT_DIR} ` +
      `(quality=${options.quality}${options.scale ? `, scale=${options.scale}` : ''}, concurrency=${options.concurrency})`,
  );
  const started = Date.now();
  let next = 0;
  let failed = 0;
  const worker = async () => {
    while (next < jobs.length) {
      const job = jobs[next++];
      const tempFile = job.outFile.replace(/\.webp$/i, '.tmp.webp');
      const args = [
        '-hide_banner', '-loglevel', 'error', '-y',
        '-c:v', 'libvpx-vp9', '-i', job.srcFile,
        '-an',
        ...(options.scale ? ['-vf', `scale=${options.scale}:flags=lanczos`] : []),
        '-c:v', 'libwebp_anim', '-pix_fmt', 'yuva420p',
        '-quality', options.quality, '-preset', 'picture', '-loop', '0', '-compression_level', '6',
        tempFile,
      ];
      try {
        await run('ffmpeg', args);
        rmSync(job.outFile, { force: true });
        renameSync(tempFile, job.outFile);
        const mb = (statSync(job.outFile).size / 1024 / 1024).toFixed(1);
        console.log(`  ok ${job.name} → ${mb} MB`);
      } catch (error) {
        failed += 1;
        rmSync(tempFile, { force: true });
        console.error(`  FAIL ${job.name}: ${error instanceof Error ? error.message : String(error)}`);
      }
    }
  };
  await Promise.all(Array.from({ length: options.concurrency }, () => worker()));
  const secs = ((Date.now() - started) / 1000).toFixed(1);
  if (failed > 0) {
    console.error(`[build:rune-anim] 失败 ${failed} 个动画（${secs}s）`);
    process.exit(1);
  }
  console.log(`[build:rune-anim] 完成 ${jobs.length} 个动画（${secs}s）`);
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
