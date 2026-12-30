# 调谐 · tune（引擎 ID 19）

对照 [Folia 0.8.6 源码](https://github.com/chthollyphile/folia-major/tree/dee99ca420944f16d0f54c6a318ccfe04f7654ce/src/components/visualizer/tune)，固定提交 `dee99ca420944f16d0f54c6a318ccfe04f7654ce`，AGPL-3.0。范围限于引擎，旧 ID 0–14 保持原映射。

## 播放和场景行为

[Tune](../rust/src/tune_upstream/mod.rs) 提供飞行、丘陵、房间、雪地四种场景、八套人物、宠物动作、逐字歌词横幅、关键词颜色和日夜主题。歌词 JSON 中的 `tuneTuning.scene` 支持 `auto`、`flight`、`hills`、`room`、`snow`。自动选景依次使用 `seed`、`sonnetSeed` 和默认值 `tune`。

- **器乐曲**使用 `{"lines":[]}` 和正曲长。以 25 秒曲目为例，无论先选 Tune 还是先传曲目，都保留宿主传来的 8.16 秒进度及播放或暂停状态。[渲染器](../rust/src/renderer.rs) 在其他样式无法绘制器乐时仍接收同步，切回 Tune 时使用最近的进度。[JNI 统计](../rust/src/lib.rs) 在处理切换命令时更新，无需再传一次歌词。
- **帧率**影响场景更新次数。歌词每帧排版，场景以 30 Hz 为目标。按 60、50、30、20 帧/秒匀速输入一秒，场景时钟分别推进 30、25、30、20 次。渲染器传入的单帧时间增量上限为 50 ms，播放器同步还会校正播放进度。
- **换场**只在已有场景且新曲目的场景 ID 不同时开始。擦除持续 800 ms 的场景时间。以 60 帧/秒输入，第 24 帧（400 ms）切到新场景的人物，第 48 帧结束。暂停或关闭动效（`motion <= 0`）会取消擦除。
- **切换样式**会重置场景，保留当前曲目的 Tune 设置和仍有效的图集区域。若场景或歌词掩码分配失败，Tune 在提交 GPU 前清空本次绘制数据和图集，重画一次，时钟只推进一次。

## 画面对照

两组对照都使用固定版本的 Pixi/WebGL2 和 Rust Vulkan，同一份模拟频谱，按 60 Hz 采样。[测试曲目](../rust/src/stage_test.rs) 长 40 秒，[16 个测试点](../tools/folia_tune_cases.json) 均在曲长内，包括 `guitar` 29.5 秒、`cabin` 36.1 秒和 `tea` 39 秒。每组包括 896×512 与 512×896 两个方向。

| 时间输入 | Rust 时钟路径 | 对照帧数 | 平均 MAE | 平均 IoU |
| --- | --- | ---: | ---: | ---: |
| 直接时间戳 | 从相邻的 `frame.seconds()` 读数推算时间差 | 32 | 0.211053 | 0.956942 |
| 播放器时钟 | 用单精度帧间隔驱动 `PlaybackClock::advance` 和 `Tune::tick` | 32 | 0.211102 | 0.956943 |

每组均与使用相同时间输入的上游比较。64 帧网格与人物画布逐字节一致，统一枚举名大小写后，人物姿态和 `scene`、`act`、`t`、`cam`、`x`、`y`、`walk`、`trick`、`cols`、`rows`、`speed`、`lanes` 这 12 个字段均一致。

两种时钟会让角色选中不同动作。横竖屏的 `room` 在 8.16 秒分别为 `LookAround` 和 `Bubbles`，`tea` 在 39 秒分别为 `Doze` 和 `LookAround`。上游也出现了同样的差异。实际手机的帧间隔和音频输入会影响结果。

### 直接时间戳组的逐帧结果

下图左列为上游参考，中列为 Rust Vulkan，右列为绝对差放大 3 倍。MAE 是全图 RGB 平均绝对差（0–255）。IoU 是亮度阈值蒙版交并比，日间取亮度小于 170 的像素，夜间取大于 85 的像素。

![调谐画面对照](tune-compare.png)

| 分辨率 | 测试点 | MAE | IoU |
| --- | --- | ---: | ---: |
| 896×512 | first | 0.28 | 0.957 |
| 512×896 | first | 0.25 | 0.958 |
| 896×512 | next | 0.28 | 0.953 |
| 512×896 | next | 0.25 | 0.954 |
| 896×512 | day | 0.25 | 0.966 |
| 512×896 | day | 0.23 | 0.968 |
| 896×512 | end | 0.27 | 0.951 |
| 512×896 | end | 0.24 | 0.952 |
| 896×512 | flight | 0.21 | 0.954 |
| 512×896 | flight | 0.24 | 0.958 |
| 896×512 | hills | 0.24 | 0.928 |
| 512×896 | hills | 0.28 | 0.923 |
| 896×512 | room | 0.11 | 0.991 |
| 512×896 | room | 0.09 | 0.996 |
| 896×512 | guitar | 0.20 | 0.930 |
| 512×896 | guitar | 0.22 | 0.932 |
| 896×512 | deck | 0.09 | 0.997 |
| 512×896 | deck | 0.07 | 0.997 |
| 896×512 | stars | 0.20 | 0.964 |
| 512×896 | stars | 0.23 | 0.967 |
| 896×512 | cabin | 0.26 | 0.943 |
| 512×896 | cabin | 0.23 | 0.932 |
| 896×512 | sky | 0.20 | 0.965 |
| 512×896 | sky | 0.23 | 0.966 |
| 896×512 | lamp | 0.20 | 0.936 |
| 512×896 | lamp | 0.22 | 0.933 |
| 896×512 | fire | 0.26 | 0.959 |
| 512×896 | fire | 0.24 | 0.960 |
| 896×512 | tea | 0.10 | 0.989 |
| 512×896 | tea | 0.08 | 0.992 |
| 896×512 | walk | 0.23 | 0.925 |
| 512×896 | walk | 0.27 | 0.925 |

这 32 帧的 MAE 范围为 0.07–0.28，IoU 范围为 0.923–0.997。指标描述最终画面的差异。网格和人物画布相同，最终像素仍受字体栅格、预乘取整和抗锯齿影响。

## 验证结果

Windows 离线全量测试通过 **141 项**（89 + 11 + 41），含单独提供夹具的 `capture_six_reference_frames`，无忽略或过滤。Tune 专项的 21 项包含在全量结果中。

| 验证路径 | 实际检查 |
| --- | --- |
| [时间线](../rust/src/stage_test.rs) | 三种尺寸各跑 601 帧，检查数值有限、尺寸为正、实例数低于上限。896×512、512×896、320×320 的峰值分别为 49、44、34。 |
| [Vulkan 像素回读](../rust/src/stage_test.rs) | 三种尺寸各从相同的初始状态开始，检查固定时间重复绘制、暂停与续播、续播后再暂停、跳转与回跳、替换与还原歌词、日夜主题和翻译层。横竖屏另做上游对照。 |
| [连续调整尺寸](../rust/src/tune_upstream/tests.rs) | 同一场景播放一秒后暂停，从横屏切到竖屏、方屏，再回到横屏。场景和行走时钟保持不变，回到原尺寸后网格与人物画布均与旋转前一致。 |
| [渲染器](../rust/src/renderer_test.rs) | 覆盖两种器乐加载顺序、非活动模式同步、短曲限时和无效输入。器乐曲和有歌词曲目各切回 Tune 24 次，每次检查前两帧。另测图集已满、仅歌词区域不足和图集重建。 |
| [Tune 行为与动作](../rust/src/tune_upstream/tests.rs) | 检查设置及回退、组合字符、歌词实例颜色、显式重拍的跳跃高度、更新频率和擦除中点与结束。8 套人物 × 31 个动作 × 6 个时点共 1,488 组。Cargo 检查汇总摘要，跨实现脚本逐组核对锚点及网格、人物 FNV32 摘要，全部相符。 |
| [Android 接口与打包](../tools/test_android_contract.py) | 6 项接口测试通过。ARM64 离线检查、release 构建、ELF 和 30 个 JNI 导出检查通过。暂存目录、测试 AAR 和 release 的原生库逐字节一致。 |
| [Android 夹具](../integration/sodapulse/FoliaStageInstrumentation.kt) | 使用 Android SDK 36 和宿主接口桩编译通过。未连接手机，尚未实测 JNI 统计、Surface 恢复、WebView 回退和帧率。 |

## 移植时的 Rust MCP 数值复核

以下数据来自移植时的存档。本次回归没有重新执行数值桥接测试或基准测试。

[提取工具](../tools/folia_parity.py) 从固定版本抽取 `spatial`、`heightAt`、`route`、`glide` 四个纯数值函数。仅对这四个函数使用 N-API scaffold，未启用替换。严格 gate 通过 1,475/1,475 条记录，覆盖原始 66/66 行，529 条新输入和 1,000 条扰动输入通过。零容差、零丢弃、零已接受差异。60,000 次 shadow 调用无差异，`contract --check` 复核通过，SHA-256 为 `511f6ea9dc9f2c9c3e59a8e13994c39d952b1b33aea84a134d531765261708f0`。

| 函数 | TypeScript | Rust 本体 | 含 N-API |
| --- | ---: | ---: | ---: |
| spatial | 17 ns | 7 ns | 75 ns |
| heightAt | 19 ns | 15 ns | 80 ns |
| route | 114 ns | 24 ns | 117 ns |
| glide | 35 ns | 5 ns | 132 ns |

含桥总体为原版的 2.9 倍，短函数的跨桥开销高于计算本身。Android 渲染路径直接使用 Rust，不经过 N-API，也没有测量手机帧率。

## 字体与限制

[歌词](../rust/src/tune_upstream/text.rs) 优先使用内置 FPX 点阵字库，缺字时尝试系统字体栅格化，仍缺字则显示占位框。[场景 ASCII 字符](../rust/src/tune_upstream/display.rs) 仅在 Windows 尝试 Consolas。Android 依次尝试 DroidSansMono、NotoSansMono、RobotoMono、Roboto，选取第一个可加载的字体，缺字时再尝试点阵字形。

这次移植没有上游 React 设置界面、透明模式、和声留白、完整实时 BeatFX 或外部 heard 时钟。离线对照使用模拟频谱，没有接入手机上的实时音频链路。

## 复现步骤

在引擎根目录用 PowerShell 运行 [复核脚本](../tools/folia_tune_verify.py)。需要可用的 Vulkan 设备、系统字体、Windows Rust 工具链和已缓存的 Cargo 依赖。上游渲染还需 Node.js、esbuild、Pixi 8.21.0、支持 WebGL2 的 Chrome 和装有 Pillow 的 Python。下面使用本机已有路径，其他环境可替换相应目录，Chrome 路径可用 `--chrome` 指定。

```powershell
$tools = 'D:\WorkBuddy\_tools'
$python = "$tools\stem-train-venv\Scripts\python.exe"
$upstream = 'D:\codex\2026-12-29\folia-major-dee99ca420944f16d0f54c6a318ccfe04f7654ce'
$frames = Join-Path $env:TEMP "folia-tune-$(Get-Date -Format yyyyMMdd-HHmmss)\frames"
& $python -B tools/folia_tune_verify.py $frames --checkout $upstream --modules "$tools\folia-parity\node_modules" --pixi "$tools\folia-tune-ref\package\dist\pixi.min.js"
```

脚本先生成两组 WebGL2 参考，再用 `FOLIA_FRAME_DIR` 指向同一目录运行 Tune 专项，最后检查动作、网格、人物和元数据，计算 MAE 与 IoU。输出目录的上一级会生成 `tune-compare.png` 和 `tune-player-compare.png`。保留帧文件后，可用 `& $python -B tools/folia_tune_verify.py $frames --check-only` 单独重跑比较。图像指标用于诊断，脚本对网格、人物、元数据和动作的差异返回失败。

仅验证 Rust 和 Android 接口时，可从引擎根目录运行下列命令。Cargo 本身不会生成 WebGL2 参考。

```powershell
python -B tools/test_android_contract.py
Push-Location rust
try {
    cargo test --locked --offline --target x86_64-pc-windows-msvc --lib tune -- --include-ignored --test-threads=1
} finally {
    Pop-Location
}
```

全量回归还包括 [Nebbia 六帧捕获](../rust/src/nebbia_upstream/reference_capture.rs)。本机已将固定版本 `8ad439f` 的 `nebbia_song` 转成下列 JSON 夹具。其他环境可按捕获模块开头的格式提供同一夹具，并指定新的空输出目录。缺少这份独立夹具时，可在测试命令末尾追加 `--skip capture_six_reference_frames`，届时会少跑一项。

```powershell
# 在 rust 目录执行
$env:FOLIA_NEBBIA_SONG = 'D:\codex\2026-12-29\tune-fix-0932\nebbia.json'
$env:FOLIA_NEBBIA_CAPTURE = Join-Path $env:TEMP "nebbia-$(Get-Date -Format yyyyMMdd-HHmmss)"
cargo test --locked --offline --target x86_64-pc-windows-msvc --lib --tests -- --include-ignored --test-threads=1
```
