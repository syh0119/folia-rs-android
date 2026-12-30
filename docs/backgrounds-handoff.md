# 共享背景接手说明

2026-12-31 更新。下一步是用 Android 真机验证切歌清图、Surface 重建和无封面时的 GPU 耗时。构建步骤见 [README](../README.md)。

## 从哪里开始

| 变更 | 代码入口 | 维护时要保留的行为 |
| --- | --- | --- |
| [背景选择与封面清理 · 12f4ecb](https://github.com/syh0119/folia-rs-android/commit/12f4ecb7b63f44746d7b0a423a78b728b66150d8) | [渲染器](../rust/src/renderer.rs) 的 `effective_bg_mode`、`set_lyrics`、`set_cover_art` | 切换样式保留全局偏好，换入歌词时重新解析本曲设置。普通和 HDR 背景都要清图 |
| [莫奈无封面优化 · e02ed9b](https://github.com/syh0119/folia-rs-android/commit/e02ed9b028a6d249552cf1dd6f530abf71a4bd26) | [背景引擎](../rust/src/backgrounds_upstream/mod.rs) 和 [莫奈着色器](../rust/src/backgrounds_upstream/shaders/monet.wgsl) | 无封面走 `fs_gradient`，有封面走 `fs`。两条路径共用文字可读性遮罩，切回隐现时动画时间连续 |

`nativeSetBgMode` 的 0、1、2 分别代表关闭、隐现和莫奈。这里的莫奈指共享背景。歌词样式 Monet 的 ID 是 9，其立绘由[独立模块](../rust/src/monet_portrait.rs)处理。

## 真机复测

先用 `nativeSetBgMode(2)` 选中莫奈，再将以下示例传给 `nativeSetLyrics`，曲长设为 10 000 毫秒。在第 2 秒暂停，切换样式和日夜主题检查画面。

```json
{
  "lines": [{"t": 0, "d": 10000, "x": "Light", "tr": "光"}],
  "miroTuning": {"transparent": true},
  "nebbiaTuning": {"behind": "backdrop"}
}
```

1. **米偌**应隐藏纸面与波纹，保留题头、歌词和已开启的译文。关闭共享背景后应显示主题底色。确认英文歌词下的中文译文有字形，页码仍为斜体。参见[米偌绘制与字体回退](../rust/src/miro_upstream/mod.rs)。
2. **雾笺**的窗外应随全局选择切换莫奈与隐现。关闭共享背景后应恢复街景。参见[雾笺设置解析](../rust/src/nebbia_upstream/analysis.rs)。
3. **换曲**时重新选中莫奈，传入只含 `lines` 的歌词。米偌应恢复纸面，雾笺应恢复街景。切至支持共享背景的 Classic 后，莫奈仍应生效。
4. **清图与重建**时先传真实封面，再用 `nativeSetCoverArt` 传入 1×1 的 RGBA 字节 `[31, 29, 46, 255]`，旋转屏幕并重建 Surface。确认莫奈显示渐变，隐现恢复默认配色，Monet 立绘和 Cappella 不残留旧图。再传 1×1 的 `[31, 29, 46, 254]`，应按有效封面处理。
5. **性能对比**使用上表两次提交构建同一宿主，固定设备、分辨率、刷新率与温度条件，分别记录有图和无图时的背景 GPU 耗时及整帧耗时。无图时只应有一次莫奈背景绘制，无需 640×360 隐现中间纹理。

## 自动复测与结果

在 Windows 仓库根目录用 PowerShell 执行。专项测试需要 Vulkan 设备和中文字体。Android 检查需要安装 Rust 的 `aarch64-linux-android` 目标。

```powershell
python -B tools/test_android_contract.py
Set-Location rust
cargo test --locked --target x86_64-pc-windows-msvc
cargo test --locked --target x86_64-pc-windows-msvc --lib -- miro nebbia_background placeholder background_policy nebbia_composes --include-ignored --test-threads=1
cargo check --locked --target aarch64-linux-android --lib
```

本次接口检查 6 项通过。Rust 默认套件 194 项通过、21 项默认跳过。另跑的 15 项专项测试全部通过，其中部分也在默认套件中。Android ARM64 编译检查通过，仍有 68 条编译警告。详见[背景回归测试](../rust/src/renderer_test.rs)、[米偌画面测试](../rust/src/stage_test.rs)和 [Vulkan 回读](../rust/src/vulkan_test.rs)。

### 优化前后对照

在 Windows Vulkan、RTX 4060 Laptop GPU 上，用独立离屏程序对比上述两次提交的共享背景。横竖屏、日夜主题、封面加载与清空、切回隐现共 120 帧，覆盖 RGBA8、BGRA8 和 RGBA16Float。17,602,380 个像素逐字节一致。此对照针对 Android 渲染代码的两个版本，未衡量与网页原版的差异。

下表是 1080×1920 夜间静止背景的单帧 GPU 时间中位数。用 Vulkan 时间戳分别测量每批 64 次绘制，交替执行两个版本，预热 5 批后各取 19 批。数据仅覆盖背景绘制，Android 真机帧率和功耗仍待测量。

| 输出格式 | 封面 | 优化前 | 优化后 |
| --- | --- | ---: | ---: |
| RGBA8 | 无 | 141.09 μs | 40.91 μs |
| RGBA16Float | 无 | 149.57 μs | 80.75 μs |
| RGBA8 | 有 | 82.91 μs | 82.72 μs |
| RGBA16Float | 有 | 84.24 μs | 84.72 μs |
