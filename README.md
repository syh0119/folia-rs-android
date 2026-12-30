# Folia RS Android

Folia RS Android 将 [Folia](https://github.com/chthollyphile/folia-major) 的 20 种歌词可视化样式移植到 Android。渲染库使用 Rust 编写，通过 wgpu 的 Vulkan 后端在 `Surface` 上绘制动态歌词，支持逐词同步和译文显示。应用负责音频播放与进度同步，还可以传入 PCM 采样和专辑封面，让动画响应音乐、背景跟随封面配色。

这个库最初为我的闭源播放器 SodaPulse 开发，可独立构建并接入其他 Android 应用。

## 歌词样式

| ID | 样式（按 ID 顺序） |
| --- | --- |
| 0–3 | Sonnet、Lumiere、Classic、Nebbia |
| 4–9 | Still、Partita、Tilt、Cadenza、Claddagh、Monet |
| 10–14 | Tempera、Hanabi、Machi、Metaphor、Cappella |
| 15–19 | [Fume](docs/fume.md)、[Pendolo](docs/pendolo.md)、[Miro](docs/miro.md)、[Diorama](docs/diorama.md)、[Tune](docs/tune.md) |

使用[注册表](rust/src/modes.rs)中的小写名称选择样式，例如 `lumiere`。Diorama 和 Tune 也支持纯音乐，传入 `{"lines":[]}` 和大于零的曲长即可。

## 接入 Android

目标设备需支持 Vulkan，当前构建面向 **arm64-v8a，Android 8.0（API 26）及以上**。仓库提供可嵌入应用的库，未附带独立 APK。

### 构建 AAR

准备 Python 3.9+、支持 2024 Edition 的 Rust 工具链、JDK 11+、Android SDK 平台和 NDK（已验证 r28c）。将 `ANDROID_HOME` 指向 SDK，在仓库根目录运行以下命令。

```sh
rustup target add aarch64-linux-android
python -B tools/package_android.py --output dist/folia-rs-android.aar --stage-dir dist/native
```

把 `dist/folia-rs-android.aar` 复制到应用模块的 `libs/` 目录，在该模块的 `build.gradle.kts` 中添加依赖。

```kotlin
dependencies {
    implementation(files("libs/folia-rs-android.aar"))
}
```

AAR 包含原生库、[Java 接口 FoliaNative](bindings/android/com/sodapulse/music/FoliaNative.java)、JNI 保留规则和许可文件。若只需要原生库与许可文件，可改用 `python -B tools/package_android.py --stage-only --stage-dir dist/native`，无需 JDK 或 `android.jar`。两种产物使用同一份 `libfolia_rs_demo.so`，应用只需打包一份。

### 连接画面与播放进度

下面的 Java 片段展示首次绘制的调用顺序。应用提供有效的 `Surface`、像素宽高、歌词和当前播放状态，进度与曲长均以毫秒为单位。

```java
FoliaNative.nativeInit();
FoliaNative.nativeSurfaceCreated(surface, widthPx, heightPx);
int mode = FoliaNative.nativeModeId("lumiere");
if (mode >= 0) {
    FoliaNative.nativeSetMode(mode);
    FoliaNative.nativeSetLyrics(lyrics, positionMs, durationMs, playing);
}
```

| 应用事件 | 调用方式 |
| --- | --- |
| 尺寸变化或画面销毁 | 用 `nativeSurfaceChanged(widthPx, heightPx)` 更新尺寸。销毁时调用 `nativeSurfaceDestroyed()`，更换 Surface 后重新绑定。 |
| 切歌、跳转或暂停 | 切歌时用 `nativeSetLyrics` 替换歌词。播放期间及跳转、暂停和恢复时用 `nativeSyncPlayback(positionMs, playing)` 同步。 |
| 更换样式或背景 | `nativeModeId` 对未知名称返回 `-1`，由应用选择回退方式。`nativeSetBgMode` 接受 0（关闭）、1（Latent）、2（Monet）。部分样式使用自己的背景。 |
| 输入音频或封面 | `nativePushPcm` 每次接收 512 个单声道 `float` 样本。`nativeSetCoverArt` 接收紧密排列的 RGBA8 字节，长度为宽 × 高 × 4。传入 1×1 的 `[31, 29, 46, 255]` 可清空封面，其他 1×1 图片仍按有效封面处理。 |
| 查看渲染状态 | `nativePollStats()` 依次返回帧率、帧耗时（毫秒）、进度（秒）、曲长（秒）、样式 ID 和暂停标记。`nativePresentedFrames()` 累计实际提交显示的帧数。 |

## 歌词数据

`nativeSetLyrics` 接受 LRC 文本或[歌词 JSON](rust/src/lyrics.rs)。下面的示例将一行分成两个词。`t` 表示从曲目开头算起的时间，`d` 表示持续时间，单位都是毫秒。`x` 是原文，`tr` 是可选译文。

```json
{
  "wordTimed": true,
  "lines": [
    {
      "t": 1000, "d": 2000, "x": "晨光初现", "tr": "The first light of dawn",
      "w": [
        {"t": 1000, "d": 900, "x": "晨光"},
        {"t": 1900, "d": 1100, "x": "初现"}
      ]
    }
  ]
}
```

<details>
<summary>样式选项与雾笺的音频分析数据</summary>

- **流光（Lumiere）** 按行判断文字方向，保留词内排版和逐词时间。可在 JSON 顶层添加 `"wordColors":[{"word":"晨光","color":"#cd4035"}]` 指定词色。
- **商籁（Sonnet）** 用歌词和 `sonnetSeed` 决定镜头。重放同一组镜头时保持两者一致，默认种子为 `sonnet`。
- **绘光（Classic）** 可从歌词 JSON 的 `title` 和 `artist` 读取片尾信息。播放结束时，应用可以直接切歌。
- **米偌（Miro）** 默认绘制纸面和波纹，跳过共享背景。要隐藏纸面和波纹，在歌词 JSON 顶层添加 `"miroTuning":{"transparent":true}`。此时显示 `nativeSetBgMode` 选定的隐现或莫奈，关闭共享背景时显示日夜主题底色。新歌词未指定该选项时恢复纸面。
- **雾笺（Nebbia）** 默认绘制自己的街景。要让窗外显示共享背景，在歌词 JSON 顶层添加 `"nebbiaTuning":{"behind":"backdrop"}`，并通过 `nativeSetBgMode` 选用隐现或莫奈。关闭共享背景或下一次传入的歌词未指定此选项时，恢复街景。可用 PCM 的频段能量驱动画面。暂停时环境动画冻结，跳转或更换主题会触发重绘。

若已有节拍、鼓点或人声分析结果，可在保留 `lines` 的同时添加以下顶层字段。三类数据均可独立省略。

```json
{
  "nebbiaAnalysis": {
    "beats": [{"time": 1.5, "downbeat": true, "rhythmic": true, "impact": 0.8}],
    "drums": [{"time": 1.5, "strength": 0.75, "kind": 0}],
    "vocal": {"fps": 50, "from": 74, "top": -17, "db": [-30, -19, -22], "onsets": [75]}
  }
}
```

节拍和鼓点按时间升序排列，`time` 的单位是**秒**。`kind: 0` 表示底鼓，强度范围为 0 到 1。`from` 和 `onsets` 使用 50 Hz 时间轴上的绝对帧号。

</details>

## 验证

在仓库根目录运行第一条命令可离线检查 JNI 接口、许可文件和样式 ID。完成上面的 AAR 构建后，第二条命令会核对原生库和 AAR 的内容。

```sh
python -B tools/test_android_contract.py
python -B tools/test_android_contract.py --stage dist/native --aar dist/folia-rs-android.aar
```

<details>
<summary>Rust 和 Vulkan 离屏测试</summary>

以下命令适用于 Windows，请在仓库的 `rust/` 目录中运行。Vulkan 离屏测试需要支持 Vulkan 的 GPU 和系统字体。

```sh
cargo test --locked --target x86_64-pc-windows-msvc
cargo test --locked --target x86_64-pc-windows-msvc --lib player_pipelines_render_after_seek -- --ignored
cargo test --locked --target x86_64-pc-windows-msvc --lib tune -- --include-ignored --test-threads=1
```

[样式测试](rust/tests/styles.rs)覆盖名称、ID、布局及离屏绘制。另见[原四款样式回归](rust/src/vulkan_test.rs)、[迁移记录](docs/style-migration-check.md)、[ID 15–19 的帧测试](rust/src/stage_test.rs)和 [Tune 画面对照](docs/tune.md#复现步骤)。

</details>

接入应用后，还需在 Android 真机上验证切歌、旋转、暂停恢复、Surface 重建和持续播放时的性能。米偌、雾笺的配置示例、封面清空步骤和莫奈性能对照见[共享背景接手说明](docs/backgrounds-handoff.md)。

## 上游与许可

本项目基于 [Folia（chthollyphile/folia-major）](https://github.com/chthollyphile/folia-major) 的歌词可视化模块。Folia 采用 [AGPL-3.0](https://github.com/chthollyphile/folia-major/blob/dee99ca420944f16d0f54c6a318ccfe04f7654ce/LICENSE) 许可，构建产物中附有[许可原文](licenses/Folia-rust-AGPL-3.0.txt)。

- Tempera、Hanabi、Machi、Metaphor、Cappella 参照 [Folia 原版](https://github.com/chthollyphile/folia-major/tree/20381e2ad5faa65f5effd6419c918ab10c8d1761/src/components/visualizer) 移植。
- Fume、Pendolo、Miro、Diorama、Tune 参照 [Folia 0.8.6](https://github.com/chthollyphile/folia-major/tree/dee99ca420944f16d0f54c6a318ccfe04f7654ce/src/components/visualizer) 移植。
- Still、Partita、Tilt、Cadenza、Claddagh、Monet 参考了 [Folia 的 Rust 移植版](https://github.com/Techuouo520/Folia-rust/tree/8ad439f92a635ad1873e3f676951f774e2a85279/crates/folia-visualizer/src/styles)。

本项目还使用了 [Folia-rust](https://github.com/Techuouo520/Folia-rust/tree/8ad439f92a635ad1873e3f676951f774e2a85279) 的 `folia-core` 和 `folia-lyrics`，具体版本见 [Cargo.toml](rust/Cargo.toml) 和 [Cargo.lock](rust/Cargo.lock)。雾笺的笔画数据另有[许可说明](licenses/nebbia-strokes/NOTICE.txt)。
