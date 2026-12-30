# Folia RS Android

SodaPulse 的 Android 原生歌词渲染引擎。播放器提供 `Surface`、歌词、播放时钟和 PCM；Rust 用 Vulkan 绘制。这个仓库只产出库，不包含演示工程、启动组件或 APK。

## 直接接入现有 SodaPulse（推荐）

**SodaPulse 不用换 Kotlin 类或改 Gradle。** 引擎实现播放器 `com.sodapulse.foliarsdemo.NativeBridge` 的全部 15 个实例 JNI 方法，输出它实际加载的 `libfolia_rs_demo.so`。名称里的 `demo` 是现有宿主 ABI 的一部分，不是演示应用。下列接法已对照 SodaPulse `cfbd727`，也可以用 `--soda-root` 检查其他检出的版本。

1. 准备 Python 3.9+、Rust 的 `aarch64-linux-android` 标准库、Android NDK（验证使用 r28c）。`cargo` 需在 PATH 上；设置 `ANDROID_HOME` 供脚本寻找 NDK，或用 `--ndk <NDK目录>` 指定。**仅构建原生包不用 JDK 或 android.jar**。在引擎根目录执行：

   ```powershell
   python -B tools/package_android.py --stage-only --soda-root F:\gemini\soda_pulse
   ```

   得到 `dist/sodapulse-stage/`。这是播放器 `FOLIA_RS_STAGE` 直接接受的目录，不需要解 AAR、改名或复制源码：

   ```text
   sodapulse-stage/
     jniLibs/arm64-v8a/libfolia_rs_demo.so
     assets/licenses/Folia-rust-AGPL-3.0.txt
     assets/licenses/nebbia-strokes/{ARPHICPL.TXT,COPYING.txt,NOTICE.txt}
   ```

2. 要让**某一次播放器构建**使用这份库，在已配置好 Flutter/Android 的 PowerShell 中运行：

   ```powershell
   $oldStage = $env:FOLIA_RS_STAGE
   Push-Location 'F:\gemini\soda_pulse'
   try {
       $env:FOLIA_RS_STAGE = 'D:\codex\folia-rs-android\dist\sodapulse-stage'
       flutter build apk --release --target-platform android-arm64 --dart-define=FOLIA_RUST=true
   } finally {
       $env:FOLIA_RS_STAGE = $oldStage
       Pop-Location
   }
   ```

   有 `FOLIA_RS_STAGE` 时宿主跳过仓内 Folia 编译，仅从 stage 获取引擎；无覆盖时仍使用宿主自己的 `native/folia_rs`。宿主已有 `assets/licenses` 时会优先打包它，`--soda-root` 因此也会核对四份许可文本。Flutter 构建和签名是播放器操作，不是本库打包脚本的一部分。

**也可以使用 SodaPulse 自带的源码构建入口**，不经上述预编译 stage。仅做宿主预检、不编译不安装：

```powershell
& 'F:\gemini\soda_pulse\tool\build_folia.ps1' -Engine 'D:\codex\folia-rs-android' -CheckOnly
```

需要用宿主脚本从源码构建 APK 时，Windows 下先将 `CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER` 指向 NDK 的 `toolchains\llvm\prebuilt\windows-x86_64\bin\aarch64-linux-android26-clang.cmd`，再去掉 `-CheckOnly`。Cargo 的实际产物在 `rust/target/aarch64-linux-android/release/libfolia_rs_demo.so`（默认目标目录）。

## 宿主接口与行为

| 宿主输入 / 读数 | 原生行为 |
| --- | --- |
| Surface 创建、尺寸变化、销毁 | 收取像素宽高；density 是 Kotlin 签名的一部分，不再把像素乘一次。窗口被替换时重建，销毁后不再向旧窗口绘制。 |
| `nativeSetLiveLrc` / `nativeSyncPlayback` | 接收播放器歌词 JSON（含 `lines`、逐词信息、标题与艺人）或歌词文本、毫秒进度、曲长及播放状态。暂停、续播和跳转由播放器时钟驱动。 |
| `nativePushPcm` / `nativeSetCoverArt` | 每块 512 个单声道 float 样本；封面为连续 RGBA8，长度必须是宽 × 高 × 4。没有模拟数据源。 |
| 模式、背景和选项 | [注册表](rust/src/modes.rs) 包含 20 个原生样式。按 ID 0–19 依次为 sonnet、lumiere、classic、nebbia、still、partita、tilt、cadenza、claddagh、monet、tempera、hanabi、machi、metaphor、cappella、fume、pendolo、miro、diorama、tune。未知名称返回 -1，由播放器回退 WebView。引擎按宿主顺序接收九项选项，翻译、日间、衬线和粗体的效果因样式而异。 |
| `nativePollStats` / `nativePresentedFrames` | 前者返回六个值：FPS、帧时毫秒、歌曲秒数、曲长秒数、模式、暂停。后者只在真正调用呈现后增加，跨 Surface 生命周期累计，供宿主监看停帧。 |

**器乐曲**需要宿主显式传入 `{"lines":[]}` 和正曲长。Diorama 与 [Tune](docs/tune.md) 支持这种输入。先传曲目或先选样式都能保留进度和播放状态。处于其他样式时，引擎记录宿主同步的进度，当前样式的统计显示进度和曲长均为 0、状态为暂停。切回支持器乐的样式后，统计随模式更新，无需重传曲目。

## 可选 Java AAR

如有其他原生调用方需要静态 [FoliaNative](bindings/android/com/sodapulse/music/FoliaNative.java) 绑定，准备 JDK 11+ 和 Android SDK 平台后，在引擎根目录运行：

```powershell
python -B tools/package_android.py --soda-root F:\gemini\soda_pulse
```

它同时生成上述 stage 和 `dist/folia-sodapulse.aar`。AAR 携带**同一份** arm64-v8a / API 26 的库、静态 Java 绑定、JNI keep 规则及 `assets/folia/licenses/`；不包含播放器自己的 `NativeBridge.class`。两个命名空间共享一个引擎和呈现计数。一般宿主可以用 `implementation(files("libs/folia-sodapulse.aar"))` 引用它。对现有 SodaPulse，推荐选 stage；若明确改选 AAR，需要禁用 Gradle 仓内的 Folia 编译（`SODA_BUILD_FOLIA=0`），不设置 `FOLIA_RS_STAGE`，且只引入这一个 AAR。三种来源不要混用。

## 验证

打包会检查 Rust 的 JNI 接收者、参数和返回类型，用 NDK 的 `llvm-readelf` 核对最终二进制的 30 个 JNI 导出（宿主 15 个 + 可选静态绑定 15 个）、SONAME、ARM64、API 26 和 16 KiB ELF 段对齐。依赖在本地已有缓存时可为打包加 `--offline`。此外：

```powershell
# 引擎根目录；若只生成了 stage，就省略 --aar
python -B tools/test_android_contract.py --soda-root F:\gemini\soda_pulse --stage dist/sodapulse-stage --aar dist/folia-sodapulse.aar

# rust/ 目录
cargo test --locked --target x86_64-pc-windows-msvc
cargo test --locked --target x86_64-pc-windows-msvc --lib player_pipelines_render_after_seek -- --ignored
cargo test --locked --target x86_64-pc-windows-msvc --lib tune -- --include-ignored --test-threads=1
```

如已有播放器编译字节码，可给 Python 验证命令加 `--host-classes <包含com目录的classpath或JAR>`（需要 JDK 的 `javap`）。不带参数运行 `python -B tools/test_android_contract.py` 可离线检查 JNI 接口及 Android 夹具与 Rust 注册表的一致性。

Vulkan 离屏测试需要 GPU 和系统字体。`player_pipelines_render_after_seek` 覆盖最初四款样式。Tune 专项覆盖器乐加载顺序、反复切换、图集容量和三种尺寸的像素回读。与上游 WebGL2 的两组时钟对照另见 [Tune 复现步骤](docs/tune.md#复现步骤)。Android Surface、后台恢复、WebView 回退和整机性能仍需真机验证。

## 歌词样式与可选的分析数据

- **流光**：按行的首个强字母确定词框的排列方向，词内保留塑形与原始逐词时钟；昼夜、衬线和字重使用宿主设置。已有词色规则的接入方可在歌词 JSON 中附带 `"wordColors":[{"word":"rain","color":"#cd4035"}]`。当前 SodaPulse 不传此表；字体缺失时设备会回退。
- **商籁**：若要重放同一套镜头，应使用相同的歌词和几何种子。歌词 JSON 可附带 `"sonnetSeed":"春天"`；不传时用上游独立组件默认值 `sonnet`，不会把首句当成曲目标识。原版应用可能另外传歌曲 ID，因此不能仅凭曲名推断两者的镜头相同。
- **绘光**：沿用原来播放器的曲名和艺人；优先使用歌词元数据，缺失的字段才从 `nativeSetLiveLrc` 的同名参数补全，两者都没有就不编造片尾信息。歌曲在最后一句结束时立即停止或换曲，不会额外延长真实播放以播完片尾。
- **雾笺**：读取宿主的昼夜、背景、封面与播放位置。暂停时冻结环境运动，但每秒仍实际呈现静止画面，避免播放器将暂停误报为停滞。暂停时跳转或更换主题会立即重画。

当前 SodaPulse 不发送预先分析的鼓点或人声轨；仅有 PCM 时仍使用原有频段能量，不从中虚构打击事件。若接入方**已经有**相应数据，可把以下可选字段放进传给同一 JNI 方法的歌词 JSON，无需新增 JNI 方法。三个数组/对象可以独立省略；beat 和 drum 的 `time` 是**秒**，不是歌词行使用的毫秒。

```json
{"nebbiaAnalysis":{
  "beats":[{"time":1.5,"downbeat":true,"rhythmic":true,"impact":0.8}],
  "drums":[{"time":1.5,"strength":0.75,"kind":0}],
  "vocal":{"fps":50,"from":74,"top":-17,"db":[-30,-19,-22],"onsets":[75]}
}}
```

事件按时间升序；`kind: 0` 表示底鼓、强度为 0 到 1。`from` 和 `onsets` 是 50 Hz 时间轴上的绝对帧号。真实输入还须保留原有 `lines`；缺失分析时歌词仍正常显示。现有播放器不会自动传自定义主题词色表、几何种子或完整艺术字体；离屏验证也不能替代 Android 实机验收。

## 上游与许可

基于 [Folia-rust](https://github.com/Techuouo520/Folia-rust/tree/8ad439f92a635ad1873e3f676951f774e2a85279)；锁定的依赖见 [Cargo.toml](rust/Cargo.toml) 和 Cargo.lock。随包保留 [Folia-rust AGPL-3.0](licenses/Folia-rust-AGPL-3.0.txt) 与[雾笺笔画数据的许可说明](licenses/nebbia-strokes/NOTICE.txt)。

## 新增样式与来源

[模式注册表](rust/src/modes.rs) 保留 ID 0–14 的原映射，新增样式使用 15–19。宿主通过现有 JNI 和同一份 `.so` 调用全部样式。

- Still、Partita、Tilt、Cadenza、Claddagh、Monet：核对 [Folia-rust 固定修订](https://github.com/Techuouo520/Folia-rust/tree/8ad439f92a635ad1873e3f676951f774e2a85279/crates/folia-visualizer/src/styles)。
- Tempera、Hanabi、Machi、Metaphor、Cappella：核对 [Folia 桌面原版固定修订](https://github.com/chthollyphile/folia-major/tree/20381e2ad5faa65f5effd6419c918ab10c8d1761/src/components/visualizer)。上游 AGPLv3 协议文本随 licenses/Folia-rust-AGPL-3.0.txt 分发，笔画数据库的原有声明继续保留。
- [Fume 15](docs/fume.md)、[Pendolo 16](docs/pendolo.md)、[Miro 17](docs/miro.md)、[Diorama 18](docs/diorama.md)、[Tune 19](docs/tune.md) 对照 [Folia 0.8.6 固定修订](https://github.com/chthollyphile/folia-major/tree/dee99ca420944f16d0f54c6a318ccfe04f7654ce/src/components/visualizer)。
- [注册表和样式测试](rust/tests/styles.rs) 检查名称、ID、布局及离屏绘制。[原四款回归](rust/src/vulkan_test.rs) 与 [ID 15–19 的帧测试](rust/src/stage_test.rs) 分开运行。

待修：Cappella、Claddagh、Hanabi、Machi、Metaphor、Tempera 未接共享翻译字幕；Metaphor、Hanabi 的部分同曲歌词更新未使缓存失效；宿主将无封面发为 1×1 不透明占位时，Cappella、Monet 会误判为有效封面。Android 真机的 1× 播放、切歌、旋转、暂停及回退需另行验收。

[Android 回归夹具](integration/sodapulse/FoliaStageInstrumentation.kt) 在播放器的 `androidTest` 源集中运行。它逐一核对 20 个样式的 ID 和横竖屏跳转，检查 `huajian`、`cinerama`、`wavelight`、`stardrift` 四个回退名称，并在释放 Surface 后检查 Tune 两种器乐加载顺序下的 JNI 统计。
