# 米偌 · miro（引擎 ID 17）

对照 [Folia 0.8.6 源码](https://github.com/chthollyphile/folia-major/tree/dee99ca420944f16d0f54c6a318ccfe04f7654ce/src/components/visualizer/miro)，固定提交 `dee99ca420944f16d0f54c6a318ccfe04f7654ce`，AGPL-3.0。范围限于引擎，旧 ID 0–14 保持原映射。

## 实现和结论

[原生模块](../rust/src/miro_upstream/mod.rs) 实现米偌纸面、双圆心渐变、三十六条正弦波、题头与序号、作者和分割线、逐字书写、关键词颜色、进出场抬升与缩放，以及译文题注。按上游行级二分选择页面，保留空行原序号、下一行截止时间和行级估算词时序。逐字路径优先使用嵌入的 AnimCJK 中线遮罩，缺少中线时回退到字体骨架淡入。雪夜、译文互换、多译文轨道、独立 keywordColors / themeColorMix、完整 CSS 颜色及可选手势未覆盖。

透明开关遵循 Folia 的[配置规则](https://github.com/chthollyphile/folia-major/blob/345a61e5d58bcd9494c9e4443647742aecf493b2/src/components/visualizer/miro/tuning.ts#L22-L31)、[背景选择](https://github.com/chthollyphile/folia-major/blob/345a61e5d58bcd9494c9e4443647742aecf493b2/src/components/visualizer/miro/entry.tsx#L30-L33)和[纸面绘制逻辑](https://github.com/chthollyphile/folia-major/blob/345a61e5d58bcd9494c9e4443647742aecf493b2/src/components/visualizer/miro/VisualizerMiro.tsx#L63-L71)。默认保留纸面，跳过共享背景绘制和封面上传，并保留全局背景选择。歌词 JSON 顶层的 `"miroTuning":{"transparent":true}` 会隐藏渐变和波纹，保留题头、歌词与译文。共享背景关闭时，Android 使用当前主题底色。切换样式再切回时保留开关，换入新歌词时只有布尔值 `true` 才启用透明。

Rust MCP 只对 `miroPage`、`resolveWriteWindowEnd` 和 `miroTiming` 的纯数据函数建立独立 scaffold。桥没有启用，也没有改动原始记录。参考工具实际调用上游 Canvas 排版和 `VisualizerMiro` effect，笔画源为空，因此参考帧对应上游的字体淡入回退路径。另有 `miro-ink` Vulkan 测试等待嵌入的“光”笔画中线，关闭淡入回退并检查真实笔画遮罩四边形，结果通过，但没有把真实笔画帧冒充为同源像素对照。

## 主机和 Android

Windows x86_64 使用离线锁定依赖。三种尺寸各 601 帧检查有限数值、正尺寸和实例上限。横竖屏的 Vulkan 离屏读回验证暂停、跳转、回跳、同曲热换歌词、译文开关和恢复。另有真实笔画读回覆盖横竖两个尺寸，页面选择测试覆盖空行、长间奏和曲终。Android ARM64 通过 `cargo check`，未在手机上运行。

~~~text
miro-ink 896x512 R=13..244, pause, seek, hot reload OK
miro-ink 512x896 R=13..244, pause, seek, hot reload OK
miro 896x512 R=13..244, pause, seek, hot reload OK
miro 512x896 R=13..244, pause, seek, hot reload OK
Miro 896x512 601 frames, peak 5811 instances
Miro 512x896 601 frames, peak 5811 instances
Miro 320x320 601 frames, peak 5811 instances
test result: ok. 57 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
test result: ok. 41 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
~~~

## 画面对照

同一份 `rust/tests/lyrics.json` 由上游 Canvas 和 Rust Vulkan 通道分别生成。左为上游参考，中为 Rust，右为绝对差放大 3 倍。图中包含横屏和竖屏的首帧、下一行、日间、结尾，以及两张译文开关帧。MAE 为 RGB 通道平均绝对差，范围是 0 到 255。IoU 为亮度阈值蒙版交并比，场景背景也会计入。数值用于诊断，不代表逐像素或真机验收。

![米偌对照](miro-compare.png)

~~~text
896 first       MAE 0.86 IoU 0.792
896 next        MAE 1.05 IoU 0.594
512 first       MAE 0.73 IoU 0.758
512 day         MAE 0.43 IoU 0.739
896 day         MAE 0.67 IoU 0.754
896 end         MAE 0.56 IoU 0.746
512 next        MAE 0.71 IoU 0.630
512 end         MAE 0.60 IoU 0.756
896 translated  MAE 0.84 IoU 0.818
512 translated  MAE 0.78 IoU 0.733
~~~

参考帧使用空笔画源，Rust 普通对照帧同样关闭真实中线以保持范围一致。真实 `miro-ink` 测试只证明中线加载、时间遮罩和 Vulkan 回跳路径可运行，不能用来推断字体轮廓与上游笔画服务逐像素一致。

## Rust MCP 复核

tools/folia_parity.py 从固定版本抽取可独立执行的数据函数。CLI 使用同一工具链完成构建、差分、严格 gate、bench 和 contract check。没有容差、豁免或已接受差异。

**miro** 记录 SHA-256 `50cf00d6ae7e1ae765221a3bd790bc55bbfeee1073cd0bdb9b54f6544666eb70`

~~~text
pass  coverage    the recorded cases ran 45 of the original's 45 lines (100%)
pass  behavior    1553/1553 recorded cases match
pass  held-out    583 fresh and 750 perturbed inputs match
Gate passed.
function                  cases orig ns/call   port alone     crossing Rust ns/call      speedup
page                        366           20            6           86           92  4.7x slower
windowEnd                   225           13            0           61           61  4.9x slower
writing                     962           26           17          122          140  5.3x slower

Timed as callers call it, crossing included. Overall 4.9x slower. Do not ship this unit for speed. Port a bigger unit where one call does more work.
~~~

纯函数桥的跨桥成本高于单次计算，Android 直接调用 Rust 引擎，不经过 N-API。

可复核文件位于本机 `D:/codex/2026-12-29/folia-parity`。同名前缀的 test、android、gate、bench、contract 和 metrics 日志对应本次分项检查。原始画面保存在 `frames` 下。
