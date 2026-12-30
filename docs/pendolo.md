# 时计 · pendolo（引擎 ID 16）

对照 [Folia 0.8.6 源码](https://github.com/chthollyphile/folia-major/tree/dee99ca420944f16d0f54c6a318ccfe04f7654ce/src/components/visualizer/pendolo)，固定提交 `dee99ca420944f16d0f54c6a318ccfe04f7654ce`，AGPL-3.0。范围限于引擎，旧 ID 0–14 保持原映射。

## 实现和结论

[原生模块](../rust/src/pendolo_upstream/mod.rs) 按默认平面视角实现弧形歌词、按行高避让、焦点缩放、字素软边扫色、跟随旋转的译文、间奏半步和尾奏定位。表盘包含六十刻度、主轮、行星轮、摆轮游丝、传动轮、秒轮和惰轮。支持三档动画强度，原生译文开关已验证。四个纯函数另做独立边界复核，1,571,649 次数值比较无差异。新增末行 renderEndTime 为零及延长至 12 秒的回归。

八帧 MAE 0.82–1.24，IoU 0.709–0.779。参考实际调用上游 Canvas2D 表盘、TS 弧线排版、断行与时序，另以 Canvas 模拟 DOM 文本和星形图标。对照时固定频谱，直接跳转按当前低频近似历史，弹簧积分、字重和细线抗锯齿仍会影响结果。未复现浏览器手势、WebGL 倾斜与轮心视角、智能节拍事件、可选封面及多轨罗马音。原生默认关闭的选项未扩展宿主接口。

## 主机和 Android

Windows x86_64，离线锁定依赖。三种尺寸各 601 帧检查有限数值、正尺寸和实例上限。横竖屏均以无封面的 Vulkan 离屏通道读回 RGBA，验证暂停时改变频谱、跳转、回跳、同曲热换歌词及恢复。仅过滤需要外部素材的手动截图。Android ARM64 通过 cargo check，未在手机上运行。

~~~text
fume 896x512 R=9..230, pause, seek, hot reload OK
fume 512x896 R=9..232, pause, seek, hot reload OK
Fume 896x512 601 frames, peak 149 instances
Fume 512x896 601 frames, peak 148 instances
Fume 320x320 601 frames, peak 148 instances
pendolo 896x512 R=8..244, pause, seek, hot reload OK
pendolo 512x896 R=8..244, pause, seek, hot reload OK
Pendolo 896x512 601 frames, peak 487 instances
Pendolo 512x896 601 frames, peak 470 instances
Pendolo 320x320 601 frames, peak 471 instances
test result: ok. 50 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 10.63s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.17s
test result: ok. 41 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.86s
~~~

## 画面对照

同一份 rust/tests/lyrics.json。左为上游参考，中为 Rust，右为绝对差放大 3 倍。图中依次为横屏 8.16 秒、11.7 秒和竖屏 8.16 秒夜间与日间。表中另含 18 秒、其余方向的结果。MAE 为 RGB 通道平均绝对差（0–255）。IoU 为亮度阈值蒙版交并比（日间小于 170，夜间大于 85），场景背景也会计入。两列边界分别为参考与引擎。数值用于诊断，不代表逐像素或真机验收。

![时计对照](pendolo-compare.png)

~~~text
896 first MAE  1.16 IoU 0.761 bbox (0, 33, 525, 484) (0, 33, 525, 484)
896 next  MAE  1.14 IoU 0.770 bbox (0, 34, 556, 492) (0, 34, 556, 492)
512 first MAE  1.24 IoU 0.731 bbox (0, 225, 453, 676) (0, 225, 453, 676)
512 day   MAE  0.98 IoU 0.709 bbox (0, 229, 452, 673) (0, 229, 453, 673)
896 day   MAE  0.88 IoU 0.722 bbox (0, 37, 524, 481) (0, 37, 525, 481)
896 end   MAE  0.82 IoU 0.761 bbox (0, 32, 452, 478) (0, 32, 452, 478)
512 next  MAE  1.11 IoU 0.779 bbox (0, 226, 404, 684) (0, 226, 404, 684)
512 end   MAE  0.84 IoU 0.761 bbox (0, 224, 452, 670) (0, 224, 452, 670)
~~~

## Rust MCP 复核

tools/folia_parity.py 从固定版本抽取可独立执行的数据函数。只对这些函数使用 N-API scaffold，未启用替换。MCP 负责分析、记录和差分，CLI 使用同一工具链完成构建、严格 gate、bench 和 contract --check。无容差，无豁免。单次调用的桥开销可见下表，Android 直接运行 Rust，未测得整帧加速比。

**pendolo** 记录 SHA-256 `ccefd2c941c280f150669be16361d6ac270942de9043fb687b52d45347e95395`


~~~text
pass  coverage    the recorded cases ran 85 of the original's 85 lines (100%)
pass  behavior    1115/1115 recorded cases match
pass  held-out    586 fresh and 771 perturbed inputs match the original (seed 859260077, 1.1s)
Gate passed.
function                  cases orig ns/call   port alone     crossing Rust ns/call      speedup
opacity                     578           16            0           75           75  4.6x slower
bass                         32           12            0           63           64  5.2x slower
axis                        220           15            0           64           64  4.4x slower
anchor                      285           17            0           84           85  4.9x slower

Timed as callers call it, crossing included. Overall 4.8x slower (geometric mean); 0 of 4 functions at least 1.1x faster.
Do not ship this unit for speed: calling across costs more than the work these functions do. Port a bigger unit (these functions together with their callers), so one call does more work.
~~~



可复核文件位于本机 `D:/codex/2026-12-29/folia-parity`。同名前缀的 test、android、gate、bench、contract 和 metrics 日志对应本次分项检查。原始画面保存在 frames 下。
