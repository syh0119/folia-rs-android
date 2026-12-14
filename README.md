# Folia RS Android (`folia-rs-android`)

Native Android **Rust + `wgpu` (Vulkan) + `cosmic-text`** lyric visualizer, porting upstream [Folia-rust](https://github.com/Techuouo520/Folia-rust) and official Folia visualizers directly to mobile Vulkan at 120–370 FPS.

## Features

- **4 Visualizers**
  - **绘光 (`Lumiere`)**: Multi-pass HDR (`Rgba16Float`) light-field, starlight decor, dynamic glyph atlas, depth-of-field blur, and bloom.
  - **商籁 (`Sonnet`)**: 7-shot editorial/collage/impact/ribbon/poster typography engine, 4 dynamic word frame ornaments, 4-layer MG geometry (`bgMG`, `ut`, `fixedGeo`, `decor`), bezier light trails, and mono-glitch/blur transitions.
  - **流光 (`Classic`)**: Seeded 5-mode justify layout, damped harmonic spring word pop (`1.4x`), accent glow halo, 5s passed-word drift, and 7s asymmetric breathing float.
  - **雾笺 (`Nebbia`)**: Night bus window shader, stroke-by-stroke fog wiping (`R8` mask), official 256×256 raindrop normal-map refraction, and gravity drip trails.
- **3 Shared Backgrounds**
  - **暗场 (`Off`)**, **隐现 (`Latent`)**, **莫奈 (`Monet`)** — driven live by the currently playing track's album cover art.
- **ColorOS Fluid Cloud Live Sync**
  - Reads live LRC lyrics, playback position, and album cover art directly via `MediaSessionManager` / Fluid Cloud metadata.

## Build

Requires Rust (`aarch64-linux-android` target), Android NDK/SDK, JDK 21, and Gradle 8.11+:

```powershell
.\build_android.ps1
```
