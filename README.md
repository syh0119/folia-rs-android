# Folia RS Android (`folia-rs-android`)

Native Android **Rust + `wgpu` (Vulkan) + `cosmic-text`** lyric visualizer, porting upstream [Folia-rust](https://github.com/Techuouo520/Folia-rust) and official Folia visualizers to mobile Vulkan.

## Features

- **4 Visualizers**
  - **绘光 (`Lumiere`)**: Multi-pass HDR (`Rgba16Float`) light-field, starlight decor, dynamic glyph atlas, depth-of-field blur, and bloom.
  - **商籁 (`Sonnet`)**: 7-shot editorial/collage/impact/ribbon/poster typography engine, 4 dynamic word frame ornaments, 4-layer MG geometry (`bgMG`, `ut`, `fixedGeo`, `decor`), bezier light trails, and mono-glitch/blur transitions.
  - **流光 (`Classic`)**: Seeded 5-mode justify layout, damped harmonic spring word pop (`1.4x`), accent glow halo, 5s passed-word drift, and 7s asymmetric breathing float.
  - **雾笺 (`Nebbia`)**: Night bus window shader, stroke-by-stroke fog wiping (`R8` mask), official 256×256 raindrop normal-map refraction, and gravity drip trails.
- **3 Shared Backgrounds**
  - **暗场 (`Off`)**, **隐现 (`Latent`)**, **莫奈 (`Monet`)** — driven live by the currently playing track's album cover art.

## Build

This repository provides a native library, not a standalone Android app. Build the ARM64 library with the Cargo command below.

## SodaPulse Android 渲染接口

依赖固定在 [Folia-rust 8ad439f](https://github.com/Techuouo520/Folia-rust/tree/8ad439f92a635ad1873e3f676951f774e2a85279)。歌词解析、ICU 分词、段落分析与时序直接使用 folia-core 和 folia-lyrics。音频分析来自 folia-player，隐现和莫奈的运动来自 folia-visualizer。雾笺使用上游 AnimCJK 数据，缺字回退到字体骨架。相关许可证和来源说明位于 `licenses/`。

- 通过 NativeBridge.nativeSetLiveLrc 输入增强 LRC、TTML、WebVTT、YRC、QRC、KRC 文本，或传入 SodaPulse 舞台的歌词 JSON。JSON 中 lines 和 w 各项使用 t、durationMs（兼容 d）、x，单位为毫秒。行级翻译使用 tr。
- nativePushPcm 接收每块 512 个单声道 float 样本。渲染线程使用 2048 点 Blackman FFT。
- nativeSyncPlayback 同步播放时钟。暂停或大幅跳转直接定位，小偏差逐帧纠正。
- 支持流光、绘光、商籁、雾笺四条原生路径。商籁沿用 Android 端已有的镜头实现。桌面版的窗口模糊发布、所有主题选项以及其他风格尚未完整移植。
- 当前呈现模式使用 FIFO。SodaPulse 集成舞台请求 60 Hz，原生渲染缓冲区短边上限为 900 px。

### 构建和验证

在 rust 目录执行以下命令。Android 链接器路径见 .cargo/config.toml。Windows 的主机测试不依赖手机。

```powershell
cargo test --locked --target x86_64-pc-windows-msvc --test animation --test styles
cargo build --release --locked --target aarch64-linux-android
```

将此仓库和 soda-pulse 放在同一目录，在 SodaPulse 中运行 `tool/build_folia.ps1`，把原生库和许可证打包进标准的 `com.sodapulse.music` Release APK。
