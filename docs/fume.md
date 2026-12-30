# 浮名 · fume（引擎 ID 15）

对照 [Folia 0.8.6 源码](https://github.com/chthollyphile/folia-major/tree/dee99ca420944f16d0f54c6a318ccfe04f7654ce/src/components/visualizer/fume)，固定提交 `dee99ca420944f16d0f54c6a318ccfe04f7654ce`，AGPL-3.0。范围限于引擎，旧 ID 0–14 保持原映射。

## 实现和结论

[原生模块](../rust/src/fume_upstream/mod.rs) 实现整篇分栏、主句选择、字号搜索、平滑相机与跨屏飞行、结尾总览、逐字印刷、盖章、几何渐变与星芒。启用共用译文层，已实测开关。保留空白行的序号、下一行截止时间和非均分音节。行级歌词依照 buildTimedWords 分配 90% 时间，按字素和英文词长计权。覆盖 450 / 900 毫秒、组合表情、标点、色词边界。旧模式仍读取原始解析结果。

八帧 MAE 0.64–1.98，IoU 0.823–0.934。参考由工具调用实际 TS 排版、相机、背景和实时文字绘制，在固定时刻收敛相机。Skia 字重就近取整百。未覆盖完整 React 生命周期、静态缓存、可选手写模式及全部自定义设置。cosmic-text 断行、字形栅格化、GPU 阴影和播放时钟与浏览器有差异。普通字符串限合法 Unicode，另用 UTF-16 单元数组覆盖孤立代理项。

## 主机和 Android

Windows x86_64，离线锁定依赖。三种尺寸各 601 帧检查有限数值、正尺寸和实例上限。横竖屏均以无封面的 Vulkan 离屏通道读回 RGBA，验证暂停时改变频谱、跳转、回跳、同曲热换歌词及恢复。仅过滤需要外部素材的手动截图。Android ARM64 通过 cargo check，未在手机上运行。

~~~text
fume 896x512 R=9..230, pause, seek, hot reload OK
fume 512x896 R=9..232, pause, seek, hot reload OK
Fume 896x512 601 frames, peak 149 instances
Fume 512x896 601 frames, peak 148 instances
Fume 320x320 601 frames, peak 148 instances
test result: ok. 46 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 10.11s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.17s
test result: ok. 41 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.76s
~~~

## 画面对照

同一份 rust/tests/lyrics.json。左为上游参考，中为 Rust，右为绝对差放大 3 倍。图中依次为横屏 8.16 秒、11.7 秒和竖屏 8.16 秒夜间与日间。表中另含 18 秒、其余方向的结果。MAE 为 RGB 通道平均绝对差（0–255）。IoU 为亮度阈值蒙版交并比（日间小于 170，夜间大于 85），场景背景也会计入。两列边界分别为参考与引擎。数值用于诊断，不代表逐像素或真机验收。

![浮名对照](fume-compare.png)

~~~text
896 first MAE  0.93 IoU 0.915 bbox (223, 242, 708, 302) (223, 243, 708, 302)
896 next  MAE  1.98 IoU 0.913 bbox (145, 147, 896, 512) (146, 147, 896, 512)
512 first MAE  1.53 IoU 0.926 bbox (31, 78, 512, 494) (31, 78, 512, 494)
512 day   MAE  1.78 IoU 0.926 bbox (32, 294, 512, 624) (32, 293, 512, 623)
896 day   MAE  0.83 IoU 0.934 bbox (224, 242, 525, 442) (224, 243, 526, 442)
896 end   MAE  0.67 IoU 0.823 bbox (79, 194, 389, 316) (79, 194, 389, 316)
512 next  MAE  1.98 IoU 0.912 bbox (0, 339, 510, 746) (0, 339, 510, 746)
512 end   MAE  0.64 IoU 0.823 bbox (51, 388, 321, 504) (51, 389, 321, 505)
~~~

## Rust MCP 复核

tools/folia_parity.py 从固定版本抽取可独立执行的数据函数。只对这些函数使用 N-API scaffold，未启用替换。MCP 负责分析、记录和差分，CLI 使用同一工具链完成构建、严格 gate、bench 和 contract --check。无容差，无豁免。单次调用的桥开销可见下表，Android 直接运行 Rust，未测得整帧加速比。

**fume** 记录 SHA-256 `d28cd0792aaaaff0340a5ffb65e3656afe28d34b2732c030067102a734fbd8c0`


~~~text
pass  coverage    the recorded cases ran 82 of the original's 93 lines (88%); never ran: fume.ts: 45-47, 49-56 (add inputs that reach them, e.g. `record --from-tests`)
pass  behavior    1188/1188 recorded cases match
pass  held-out    925 fresh and 1000 perturbed inputs match the original (seed 13009954, 1.4s)
Gate passed.
function                  cases orig ns/call   port alone     crossing Rust ns/call      speedup
seed                        215           31           10          159          169  5.5x slower
scale                       229           21            1           72           73  3.5x slower
visual                      358           23            2           75           77  3.4x slower
printed                     386           20            1           91           92  4.7x slower

Timed as callers call it, crossing included. Overall 4.2x slower (geometric mean); 0 of 4 functions at least 1.1x faster.
Do not ship this unit for speed: calling across costs more than the work these functions do. Port a bigger unit (these functions together with their callers), so one call does more work.
~~~

**fumedetail** 记录 SHA-256 `66c475d45a3d608c4f9d1a1442762a4ed74e37fe1c7783310365778653cd3011`


~~~text
pass  coverage    the recorded cases ran 65 of the original's 65 lines (100%)
pass  behavior    528/528 recorded cases match
pass  held-out    449 fresh and 500 perturbed inputs match the original (seed 700373387, 0.9s)
Gate passed.
function                  cases orig ns/call   port alone     crossing Rust ns/call      speedup
seedUnits                   206           93           11           95          106  1.1x slower
timedPrinted                322           46            2          110          112  2.4x slower

Timed as callers call it, crossing included. Overall 1.7x slower (geometric mean); 0 of 2 functions at least 1.1x faster.
Do not ship this unit for speed: calling across costs more than the work these functions do. Port a bigger unit (these functions together with their callers), so one call does more work.
~~~


可复核文件位于本机 `D:/codex/2026-12-29/folia-parity`。同名前缀的 test、android、gate、bench、contract 和 metrics 日志对应本次分项检查。原始画面保存在 frames 下。
