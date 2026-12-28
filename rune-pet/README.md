# rune-pet

`oc-pet` 的 Rune 原生桌面宠物实现（Rust GPU UI，不再依赖 Electron 运行时）。

## 功能

- 透明置顶桌宠窗口，播放 `assets/rune-anim/*.webp` 动画 WebP：由 `assets/webm/*.webm`（640×360 / 24fps VP9-alpha）经 `npm run build:rune-anim` 离线转换，使用 Rune 流式动画解码 + 双缓冲切换（等待新动画解码期间保留旧画面，不闪空）
- 点击效果：点击回应动画池随机播放 + 220ms Q 弹挤压（脚底锚定，easeOutBack 约 4% 过冲）+ 点击音效；点睡着的宠物会压一下并唤醒
- 多显示器适配：跨屏拖动/抛掷、屏幕边界与空洞、按所在屏 DPI 缩放、显示器热插拔重排、`/position` 基于工作区外接矩形
- 拖拽 1:1 跟手（绝对桌面物理坐标）、弹簧释放初速估算、双击弹弓、逐屏抛掷物理（与原版 `throw.ts` 同口径）
- 命中区动态点击穿透（身体命中框内可交互、框外穿透，拖拽/飞行期间自动保持可交互）
- 点击音效（`assets/sound/click-duck.wav`，100ms 节流）、Windows 原生系统通知（`rune-notify`，尊重通知开关与前台静默设置）
- 第三方远程 URL 动画与气泡配图（WinHTTP 下载后交给 Rune `ImageCache` 解码，支持 WebP/GIF/APNG/PNG/SVG 等图片格式；不支持 webm/mp4 视频）
- 点播播放回执：上报 playing / ended / failed(asset-load, decode-error) / cancelled(superseded)
- 气泡窗口、睡觉/醒来（start → loop → end）、动作点播、位置/抛掷/占用锁指令
- 右键菜单：打开 AI 设置、天气、待办、笔记、碎碎念、对话、动作、睡觉、重载配置、回到初始位置、隐藏、退出
- 系统托盘图标与菜单
- Rune 原生设置窗：AI 设置（跟随 OpenCode / 自定义服务商、profile、分服务商密钥、测试连接、拉取模型、查询余额、自动碎碎念）
- 桌宠配置（侧边栏分页、每页独立保存）：宠物与位置、行为与开关、外观与字体、拖拽与手感、动作频率、对话与上下文、余额与环境、高级（落盘路径与恢复默认）
- 与宿主通过原 `dsh-pet-bridge` 管道协议通信（stdout 请求 + 本地 HTTP `/respond` 回调，支持 `/quit` 优雅退出）

> 已清理 oc-pet 宿主中未接入的废弃设置：语音合成/识别（TTS/ASR）、PowerContext 长期记忆、自动化任务静默、DeepSeek 语音密钥，以及高级页中的 Electron 运行时/缓存路径与内置默认路径。

## 构建

标准 Windows 开发 / CI 环境（安装 Visual Studio Build Tools，默认 MSVC toolchain）直接：

```powershell
cd rune-pet
cargo build --release
```

需要 Rust `>= 1.99`。产物位于 `rune-pet/target/release/rune-pet.exe`。`Cargo.toml` 中 `rune` / `rune-notify` 是固定到上游 `anomalyco/rune` 提交 `46d482a99c575cacd11a435662526dd2b35d618f` 的 git 依赖，首次构建由 Cargo 自动拉取并写入 `Cargo.lock`。

### 动画素材

Rune 无法直接透明播放 VP9-alpha WebM（Windows Media Foundation 不保留 alpha），因此播放使用 `assets/rune-anim/*.webp`：

- 源素材 `assets/webm/*.webm`（约 55 MB，随仓库提交）
- 生成物 `assets/rune-anim/*.webp` **不提交到 git**（见仓库根 `.gitignore`），由 `scripts/build-rune-anim.mjs` 在构建/发布前生成：

```sh
# 仓库根目录执行；需要 PATH 中有带 libvpx-vp9 与 libwebp_anim 的 ffmpeg
npm run build:rune-anim                    # 增量生成缺失/过期文件
npm run build:rune-anim -- --force         # 全部重新生成
npm run build:rune-anim -- --quality 70 --scale 480:270
```

这是构建期转换而非运行期转换：运行期转换需要用户机器自带 ffmpeg/libvpx，且首次启动要花约一分钟以上；上游 dsh-pet 同样不把生成的播放素材提交进源码仓库，而是在打包/发布阶段产出。发布包或发布 zip 需包含生成后的 `assets/rune-anim` 与编译产物。

### 无 Visual Studio Build Tools 的本机兜底（windows-gnu）

当前开发机使用 rustup 的 `x86_64-pc-windows-gnu` 目标 + `rust-lld`（仓库不内置任何机器相关路径，全部用环境变量指定）：

```powershell
# 一次性：安装 windows-gnu std 与 rust-mingw 运行时（若尚未安装）
# 需要 dlltool（MSYS2 mingw-w64-x86_64-binutils）在 PATH，用于 raw-dylib 导入库生成
$env:RUSTUP_TOOLCHAIN = 'stable'
$env:PATH = "$env:TEMP\msys-binutils\mingw64\bin;$env:PATH"
$lib = "$(rustc --print sysroot)\lib\rustlib\x86_64-pc-windows-gnu\lib"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = 'rust-lld'
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = 'rust-lld'
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS = "-C link-self-contained=yes -L native=$lib -L native=$lib\self-contained"
cargo build --target x86_64-pc-windows-gnu
```

产物位于 `rune-pet/target/x86_64-pc-windows-gnu/debug/rune-pet.exe`。`rustc` 路径 / target 布局不同的机器按本机情况调整 `$lib` 或直接改用标准 MSVC 构建 / CI。

## 开发检查

```powershell
cd rune-pet
cargo fmt --all -- --check
cargo clippy --all-targets --no-deps -- -D warnings
cargo test
```

CI（`.github/workflows/ci.yml`）在 `windows-latest` 上跑 fmt / clippy / test，并在 `ubuntu-latest` 上跑根目录的 `npm run typecheck` / `npm run test:unit`。

## 代码结构

`src/main.rs` 只保留模块声明与入口，各职责按模块拆分：

```
src/
  main.rs            入口（仅模块声明）
  app.rs             Rune App 装配、窗口/托盘/生命周期
  runtime.rs         首帧 setup、poll 帧循环、状态长轮询、按键
  prelude.rs         常用 std / Rune 类型重导出
  constants.rs       尺寸、命中盒、路由常量
  state.rs           PetState / DragState / PendingAnim 等运行时状态与初始化
  config.rs          PetConfig / AiData 解析、默认值、动画池、随机选择
  geometry.rs        Rect / Monitor / Desk、多屏几何与角落定位
  physics.rs         Q 弹曲线、接触面求解、逐屏抛掷物理与初速估算
  animation.rs       动画双缓冲、远程 URL 动画、播放回执、睡眠动画链
  window.rs          窗口尺寸/位置/DPI/点击穿透/气泡定位
  actions.rs         右键菜单、待办/笔记/对话面板、动作与命令
  state_machine.rs   宿主 /state 叶子应用（含 data=null 跳过规则）
  notify.rs          通知帧 → toast 文案
  status.rs          环境/余额/工作状态文本解析
  settings/          AI/桌宠配置读写与接口请求
  ui/
    pet.rs / bubble.rs / panel.rs
    widgets.rs       表单/按钮/开关等共用控件
    settings/        设置窗外壳 + 分页（AI 设置、桌宠配置、物理手感、对话/环境/高级）
  bridge.rs          宿主 bridge 管道协议
  platform.rs        Windows FFI（全局光标、音效、通知窗口、WinHTTP）
  tray.rs            托盘图标与菜单
```

单元测试分布在 `geometry`、`physics`、`config`、`notify`、`status`、`bridge` 模块内，覆盖纯逻辑（多屏夹取、角落定位、碰撞反弹、配置解析、通知文案裁剪、随机池、HTTP 头解析等）。

## 与宿主对接

宿主 `src/dsh/host/plugin/desktop/spawn.ts` 是唯一的桌宠启动路径（Electron helper 已移除），会查找并启动本目录的构建产物：

- 环境变量 `OC_PET_RUNE_PATH`（兼容 `DSH_PET_RUNE_PATH`）可显式指定可执行文件
- 默认查找顺序：`rune-pet/target/x86_64-pc-windows-gnu/release` → `debug` → `target/release` → `target/debug` → `rune-pet/rune-pet.exe` → `rune-pet/bin/rune-pet.exe`
- 通过 npm 安装时包内没有本地构建产物，宿主会按 `runtime.json` 从 GitHub Release 下载运行时压缩包到 `<数据目录>/runtime/<version>/`（见仓库根 README 的“运行前提与首次启动”），再启动缓存里的 `rune-pet.exe` 与 `assets/rune-anim`
- 宿主注入：`DSH_PET_BRIDGE=1`、`DSH_PET_CALLBACK_TOKEN`、`DSH_PET_HOST_PID`、`OC_PET_RUNE_ASSETS`、`OC_PET_RUNE_ICON`

演示/调试可直接运行：

```powershell
$env:OC_PET_RUNE_ASSETS = "$PWD\assets\rune-anim"
$env:OC_PET_RUNE_ICON = "$PWD\assets\logo.png"
.\rune-pet\target\x86_64-pc-windows-gnu\debug\rune-pet.exe
```

不设置 `DSH_PET_BRIDGE=1` 时使用内置演示配置运行。
