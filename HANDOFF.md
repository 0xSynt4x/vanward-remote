# 交接说明 · CPU 渲染版界面

> **当前状态（2026-12-24 发布）**：界面已补齐并真机验证可用——登录、状态、拖环调温（松手下发一次）、7 模式图标+悬停、预约 3 槽统一温度一条指令、开关机全部在 E60-A7Pro-33 真机通过。已知限制见 README「已知限制」。本文下方是开发过程的交接历史（半成品阶段记录），与当前状态冲突时以本横幅、`AGENTS.md` 和 README 为准。
> 接手前先读：`AGENTS.md`（协议坑、两套寄存器布局）、本仓库 `design/`（设计说明）、`docs/protocol.md`。

## 一句话现状

纯 CPU 渲染（winit + softbuffer + tiny-skia + ab_glyph）的桌面壳**只画到第 1 步**：背景 + 温度圆环 + 中心文字能跑、能截图。信息卡、模式排、电源按钮、弹窗、登录页**全是空函数**。协议层完成且真机验证过，但新版界面**一次都没连过真机**。

---

## 项目结构

Cargo workspace，三个 crate。`target/` 已忽略，不入库。

### `core/` —— 协议库（稳定，真机验证过，这次没动）

- `src/protocol.rs` —— WebSocket 帧编解码、P/Q 两套寄存器布局常量、模式表、`Command`（生成 `idx,val,…` 写入串）。依赖为零，14 个测试里大半在这。
- `src/client.rs` —— HTTP 客户端：登录、设备列表（含家庭）、`autoLogin`、发指令；`HeaterState::from_status` 把 40 长 P 数组解成结构体。
- `src/store.rs` —— session 持久化。Windows 走凭据管理器（`keyring` + `windows-native` feature，**不能去掉**，否则静默走内存 mock）。
- `src/lib.rs` —— 错误类型 `Error`（网络 / 服务器拒绝 / 验证码 / 协议 / 存储）。

### `runtime/` —— 连接层（新写，编译过、单元测试过，**未真机验证**）

- `src/lib.rs` —— `Handle`（UI 持有）+ 工作线程 `Worker`。工作线程独占阻塞 socket 跑「autoLogin → 连 wss → 等 0.8s → 发登录帧 → 收状态 → 60s 心跳」，控制指令走 HTTP 串行发。乐观更新：HTTP 成功即按预期状态上屏，设备上报一致才算确认，4 秒没等到回滚并报「设备未响应」。还提供 `Handle::demo()` 给截图/演示用，不连网。
- `src/ws.rs` —— 在 tungstenite 上收发厂商的 `[op][len][json]` 二进制帧；读超时返回 `None` 让线程回头处理 UI 消息。

### `desktop/` —— 界面壳（纯 CPU，**半成品**）

| 文件 | 负责 | 状态 |
|---|---|---|
| `src/main.rs` | winit 事件循环、softbuffer 上屏、DWM 圆角、截图模式、重画调度 | 能跑；留有调试打印 |
| `src/app.rs` | 全部状态、动画缓动、交互逻辑（拖环/滚轮/模式/开关机/弹窗/登录） | 逻辑写了，但只有圆环部分被验证 |
| `src/canvas.rs` | 每帧入口：建 Pixmap → 调 draw → 打包成 softbuffer 要的 `0x00RRGGBB`；内嵌字体单例 | 能跑 |
| `src/theme.rs` | 设计令牌：颜色、几何常量、模式表、温度色标、缓动函数 | 有测试 |
| `src/text.rs` | ab_glyph 排版画字；按字符选字体（ASCII→Inter，其余→Noto Sans SC）；`draw_centered` 按墨迹居中 | 能跑 |
| `src/icons.rs` | 手写 SVG 路径解析器 + tiny-skia 描边，路径照抄 `design/icons.svg` | 有测试，通过 |
| `src/geo.rs` | `Pos` / `Rect` | 完成 |
| `src/hit.rs` | 命中测试：所有可点区域的矩形 | 写了，未逐个验证 |
| `src/draw/mod.rs` | 绘制入口 + 分阶段计时日志 | 完成 |
| `src/draw/bg.rs` | 背景渐变/顶部微光/底部水光（逐像素）+ 圆环（128 段弧、光晕、柔光盘、白点）+ 中心文字 | 能跑，有视觉问题见下 |
| `src/draw/cards.rs` | 剩余热水 / 新鲜度 | **空函数** |
| `src/draw/modes.rs` | 7 个模式 | **空函数** |
| `src/draw/power.rs` | 电源按钮 | **空函数** |
| `src/draw/sheets.rs` | 预约弹窗 / 时间选择器 / 设置 / 登录页 | **空函数** |
| `src/draw/topbar.rs` | 顶栏（连接点、齿轮、最小化、关闭）+ toast | **空函数** |

### `assets/` —— 内嵌字体

- `cjk.ttf`（119 KB）—— Noto Sans SC，子集化到界面用到的 ~150 个汉字 + ASCII。OFL 开源。
- `num-light.ttf`（82 KB）/ `num.ttf`（81 KB）—— Inter Light / Regular，子集化到 ASCII + 符号。OFL 开源。
- `subset.py` —— 重新子集化的脚本。**界面加了新汉字就要重跑它**，否则显示豆腐块。它从 `C:\Windows\Fonts\NotoSansSC-VF.ttf` 和 `assets/inter/extras/ttf/Inter-*.ttf` 读源字体；Inter 的解压目录已删，重跑前要重新下载 Inter 4.1。

### 其它

- `reference/` —— 万和官方 app 的 JS bundle 和云端 H5 控制页，协议逆向的原始依据。第三方代码，体积大。
- `协议逆向方法.md`、`设计需求.md`、`AGENTS.md` —— 项目文档。

---

## 构建与运行

**环境**：Windows 11（DWM 圆角依赖 11；10 上窗口会是直角，其它功能不受影响）、Rust stable（本机 1.100）、MSVC 工具链。

```powershell
# 在仓库根目录
cargo test --release                             # 全部测试（协议 + 连接 + 界面）

cargo run                      # 调试运行（有控制台）
cargo run --release            # 正式运行

cargo build --release --features screenshot   # 带截图功能编译
```

### 环境变量

| 变量 | 作用 |
|---|---|
| `RUST_LOG` | 日志级别。`warn` 默认；`heater_desktop=debug` 会打印每帧各阶段耗时 |
| `HEATER_DEMO` | 演示模式，**不连网**，直接画一个固定状态。取值：`heating` `keep` `standby` `off` `reserve` `time` `settings` `login`。不设则正常走登录 |
| `HEATER_SHOT` | 截图模式。给一个 PNG 路径，渲染若干帧后存图并退出。需要 `--features screenshot`。本机开发会话截不了屏，所以用它来看效果 |

```powershell
# 例：看加热态
$env:HEATER_DEMO='heating'; $env:HEATER_SHOT="$env:TEMP\shot.png"
cargo run --release --features screenshot
```

**注意**：`main.rs` 里截图帧数现在是 `shot_frames == 12`（第 123 行），这是调性能时改的，12 帧时动画还没到位。要看稳定态改回 90–150。

### 真机登录

不设 `HEATER_DEMO` 启动 → 显示登录页（**目前是空的**，见下）→ 输手机号密码 → session 存 Windows 凭据管理器 → 下次启动自动进主界面。密码不经过任何文件。**万和单账号单会话**，调试别和手机 app 登同一个号，会互相顶掉。

---

## 当前真实状态（界面）

### 画出来了、看着对的

- 窗口 340×500 无边框，DWM 圆角
- 背景纵向三段渐变 `#161e2a → #10151e → #0d1219`，线性空间合成
- 顶部冷蓝微光
- 圆环轨道（整圈 3.5px，6% 白）
- 渐变弧：从 12 点顺时针，128 段逐段取色，35℃ 在 12 点、75℃ 转满一圈；按 SVG 的左下→右上线性渐变取色
- 弧的三层柔光（线宽 +6/+12/+20px，透明度递减）
- 弧端白点 + 投影；拖动时有热光
- 状态行（火苗 + 「加 热 中」）、「当前水温」说明字
- 大字当前水温：Inter Light 70px，按墨迹对圆心居中，颜色跟温度色标
- ℃ 挂数字右上角
- 发丝分隔线（34px 渐隐）
- 目标行分段上色：「目标 50° ↑4°」

### 没画对 / 没画的（按我最后的判断）

1. **底部水光看不见。** 加热态设计是底部一片暖橙微光，截图里底部是平的。`a_glow_bottom` 的目标 alpha 是 0.20，在线性空间加到已经不亮的底色上，可能太弱；也可能椭圆参数（中心在面板底下方 130px、半径 0.7×340 × 210）算得让光大多落在面板外。**没定位到是哪个。**
2. **柔光盘几乎看不出。** 设计是环内一圈从中心 38% 位置散开的白光（峰值 5.5% 不透明度）。我用 36 层同心圆叠加，叠加后的实际亮度没验证过，截图里看不出来。
3. **整体比设计稿暗。** 同样的 hex，浏览器里看着亮、这里看着暗。背景是按线性空间加光再转回 sRGB，但底色三段渐变的插值我也放在线性空间做了，而 CSS 的渐变是在 sRGB 空间插值的——中段会比预期暗。这是一个明确可疑点，**没改**。
4. **状态行和「当前水温」挨得近。** 两行中心差 15.5px，字高 11/10px。设计稿 CSS 行高是 16/15 但有 flex gap。
5. **大字居中：我判断是对的，但寒哥看截图说偏左。** 实现是按墨迹（glyph 轮廓框）居中，不是按 advance 框。如果是偏左，可能是 `℃` 挂在右侧把视觉重心拉过去了，或者墨迹框算错。**没量像素验证。**
6. **信息卡、模式排、电源按钮、顶栏、toast、预约弹窗、时间选择器、设置弹窗、登录页——全部没画。** 对应的 `draw/*.rs` 是空函数。但 `app.rs` 里它们的交互逻辑和 `hit.rs` 里的命中区域都写了，接手时画出来就能接上。
7. **连接指示灯、齿轮、最小化、关闭按钮没画**——顶栏是空的。所以现在**没法关窗口**（只能 Alt+F4 或任务管理器），也没法拖（拖动靠点到空白区触发 `drag_window`，这个逻辑在，但顶栏没画所以只能从面板空白处拖）。

---

## 性能现状

release 版，`HEATER_DEMO=heating`，340×500，单帧：

| 阶段 | 耗时 |
|---|---|
| 背景（170k 像素逐个 powf + sqrt） | ~5.1 ms |
| 圆环（约 500 次 `fill_path` / `stroke_path`） | ~11.5 ms |
| 中心文字（70px 大字 coverage 光栅化 + 合成） | ~11.8 ms |
| **合计** | **~28 ms / 帧** |

静止时**不重画、不占 CPU**（`ControlFlow::Wait`，只有 `needs_redraw` 或 `animating` 才请求下一帧）。动画期间约 30–35 fps。

**瓶颈判断**：
- 圆环：36 层柔光盘 + 128 段弧 × 4 遍（3 层光晕 + 本体）≈ 550 次独立路径调用，每次 tiny-skia 都走完整光栅化。**改进方向**：128 段合成一条 path 再 stroke（颜色渐变会丢，可改成 8–16 段分组），柔光盘改成逐像素径向渐变混进背景那一遍里。
- 文字：大字每帧重新光栅化。数字不变时可以缓存 glyph 位图。
- 背景：可以用查找表替代逐像素 `powf`。

**未解释的异常**：有一次 release 版 30 秒只跑了 64 帧（约 470 ms/帧），另一次 40 秒没跑完 150 帧。但同样的二进制 12 帧只用 265 ms。怀疑和本机开发会话里 DWM 不给窗口发 `RedrawRequested`、`request_redraw` 被节流有关（这个会话截不了屏，窗口可能不在可见桌面）。**在正常桌面会话里没测过，不能下结论。**

debug 版每帧约 600 ms，没法用，只能 release 跑。

---

## 已知 bug 和没解决的问题

1. **界面从没连过真机。** `runtime` 的 socket 循环、乐观更新、确认/回滚全靠读代码和两个单元测试，一次真实连接都没跑过。
2. **登录页是空的**，所以正常模式（不设 `HEATER_DEMO`）启动后什么都看不到，也登不了。
3. **顶栏空的**，关不了窗、看不到连接状态。
4. **`main.rs` 留着 3 条调试 `eprintln!`**（第 106 行每帧打一条计时；第 142、160 行启动时各打一条）。正式版要删。
5. **截图帧数是 12**（第 123 行），应该是 90–150。
6. **`app.rs` 的 `activate` 里 `Hit::Phone | Hit::Password => self.focus = Some(h)`** 写在 `_ => {}` 之前，但 `focus` 字段在 `pointer_down` 时没清，切换焦点的行为没验证。
7. **预约弹窗的「确认」按钮命中区**（`hit.rs`）按右上角 48×22 算，和 `app.rs` 里 `sheet_rect` 的高度 172 是分开写的，**没验证两者对得上**。
8. **`app.rs::demo_state` 的 `login` 分支**把 `POWER` 设 0 但仍塞了一个 state；`tick` 里「有连接+有状态就跳主界面」的逻辑在 demo 模式下可能把 login 页踢走。**没验证**（登录页本来也是空的）。
9. **窗口是在 `resumed` 里用 `el.create_window` 建的**（winit 0.30 推荐写法）。编译时仍有一条 `EventLoop::create_window` 已废弃的警告，是 winit 自己内部触发的，不是我们调的。
10. **字体子集是硬编码的字符串清单**（`assets/subset.py` 里的 `CJK_TEXT`）。界面加了新字（比如新的 toast 文案）就会显示方框。重跑脚本前要先更新这个清单。
11. **`℃` 符号**走 CJK 字体（Noto Sans SC），和数字（Inter）不是一套，视觉上可能不协调。设计稿用的是 DIN Alternate / Segoe UI 的 ℃。
12. **设计稿要求窗口透明圆角**，softbuffer 在 Windows 上不支持透明（走 `CreateDIBSection` + `BitBlt`，丢 alpha）。我改成了不透明窗口 + DWM 系统圆角。Win11 上效果接近，但**圆角是 DWM 的固定半径（约 8px），不是设计的 18px**，而且 Win10 上没圆角。
13. **拖动窗口**：靠「点到空白区触发 `drag_window`」。圆环的命中区是环带 ±18px，圆心文字区不算控件，所以点大字能拖。**没实测。**
14. **`runtime::Worker::pick_device`** 取第一个 `online || model.starts_with("E60")` 的设备——如果账号下有多台设备会拿错。寒哥家只有一台，暂时没事。
15. **`Handle` 不能 Clone**（里面有 `Receiver`），整个 app 只能持一份。当前代码是这么用的，没问题，但接手别想着多处持有。
16. **`runtime` 的 `Msg::Session` 变体没人构造**，死代码，警告。

---

## 协议层（`core/`）在哪、完成度

**位置**：`core/src/`。**完成度：完成。** 这是上一轮就做好的，这次一行没改，16 个测试（core 14 + runtime 2）在推送的树上刚跑过，全过。

### 真机验证过的

- **登录** `POST /api/user/login {mobile,password,code}`，密码明文，响应 PascalCase。
- **设备列表**：个人绑定 + 家庭（`userGetFamilyList` → `userGetFamilyDeviceDetailList`）。
- **`autoLogin` 必须在连 WebSocket 之前调**，否则 socket 回 `Error 1102`。
- **控制走 HTTP** `sendCtrlCommandToDevice {uuid,token,deviceId,command}`，`command` 是稀疏 `idx,val,idx,val`，成功回 200 空 body。
- **WebSocket** `wss://rubyusercomet.vanward.com:2301/ws`，帧 `[op:1B][len:4B BE][JSON]`；连上等 0.8s 发 op0 `{Id,Token}`，回应就带 `Devices[].Status`；op34 是状态推送；心跳 op10 每 60s。**别发 op3、别在登录前发心跳。**
- **两套寄存器布局**：报状态用 P 布局（40 长），收指令用 Q 布局（稀疏对）。拿 P 数据直接写会指哪儿都不对——曾经因此关机三次。
- **模式表**：普通 1(42) · 瀑布洗 12(80) · 速热洗 3(42) · 健康浴 10(80) · 省电浴 32(45) · 峰谷节能 4(42) · 预约 256(75)。**智慧洗 40 写入没通过**（切了没反应）。
- **温度**：可设 35–75，固定模式写 80（不能被 clamp 砍掉）。当前水温是实测值，显示时不要裁剪。
- **预约**：时间存在 `[12..17]`，**只在预约模式（P[4]=11）下可读**；切回普通模式这几个寄存器被回收存时钟，所以「预约每次打开都不一样」。改时间必须槽关着：`8,h,9,m`。
- **关机** `0,0,19,0` · 开机 `0,1` · 设温 `0,1,4,T`。

详细字段和踩坑记录在 `AGENTS.md` 和 `协议逆向方法.md`。

### 没验证 / 没做的

- 图形验证码（登录 409）—— 识别到会报错，但没法输入验证码。
- 智慧洗写入格式。
- `runtime/`（连接层）整体——见上，一次没连过真机。

---

## 2026-12-24 Muse 接手后状态

- 界面绘制已补齐：顶栏、信息卡、7 模式、电源、预约弹窗、时间选择器、设置、登录、toast。离屏截图：`HEATER_DEMO=<heating|keep|standby|off|reserve|reserve-sheet|time|settings|login|offline|toast> HEATER_SHOT=<png> cargo run --release --features screenshot`（不建窗口，Linux 可跑；`HEATER_BENCH=600` 测单帧耗时）。
- 预约槽存本机（`desktop/src/persist.rs`，Windows `%APPDATA%\heater-remote\slots.txt`）：弹窗显示本机值，确认时三步下发（全关→写全部时间→开掩码），切模式不再乱。仅当预约模式运行中（寄存器可读）才采纳设备上报值。
- 性能（Linux release，600 帧均值）：加热 3.8ms/帧、预约弹窗 5.0ms、登录 1.2ms；静止零重画。手段：背景 sRGB 合成+缓存表、圆环单 path 渐变描边、形状/图标/字形覆盖掩码缓存。
- 字体子集补了「峰有没绑」等缺字（`assets/subset.py` 支持 `NOTO_SANS_SC` 环境变量指定源字体）。
- 仍未真机验证：runtime 连接层、预约三步下发顺序、窗口拖动/DPI（需 Windows 实机）。
---

## 2026-12-24 小满接手（本机 Windows 实机）

### 实机问题 1：连不上 —— 已修，真机验证通过

根因是**三个 bug 叠加**，全在 `runtime/src/lib.rs`，全是上一轮交接前就埋下的：

1. **TLS 握手用 100ms 读超时。** `connect_with_timeout` 先把 socket 读超时设成 100ms（给后面的轮询用），再调 `tungstenite::client_tls` 做握手——握手要读服务器响应，100ms 内到不了，直接 `os error 10060`。表现：日志每 6 秒一条「ws connect failed」，永远连不上。**修**：握手用 10 秒超时，握手完成后再切到 100ms。
2. **读循环把轮询超时当成 EOF。** `read_frame` 在 100ms 没读到时返回 `Ok(None)`，循环里 `Ok(None) => break` 把它当断线——连上也立刻断。**修**：`Ok(None) => {}`，继续循环。
3. **乐观更新自锁死锁。** `if let Some(s) = self.shared.lock().unwrap().snap.state.clone() { self.publish_state(...) }`——`if let` 的 scrutinee 临时 guard 活到块尾，`publish_state` 里再 lock 同一个不可重入 Mutex → 工作线程死锁，UI 跟着卡。**修**：先 clone 到局部变量再进 `if let`。另修了「下发值和当前一样时误报设备未响应」：设备不会为没变化的设定推状态，现在当场确认。

**真机验证（本机 MSVC 编译，用寒哥已存的 session）**：启动 1 秒内连上，拿到真实状态 `power=true mode=11 target=75 current=74 mask=1`，预约三槽 08:54 / 01:26 / 08:56 读出；GUI 显示已连接、待机、61℃、剩余热水 75%、预约高亮。下发 `SetTemp 75`（与当前值相同）HTTP 200 且当场确认。

**没验证的**：真正会改变状态的指令（切模式、改温度、改预约）——现在热水器在预约模式保温，没动。要用 `probe --act temp=N` 发一个不同的值才能验证设备推送确认这一步。

交叉编译链路的嫌疑**排除**：MSVC 版每一层都通，问题在代码不在工具链。

### 实机问题 2：字体小 —— 根因找到，已补偿

**不是缩放系数**：实机 `window 340x500 px, scale 1`，大字「0」实机 50px / 离屏 49px，一样。

**根因是字体换了**。设计稿字体栈 `"DIN Alternate","Segoe UI",system-ui`，寒哥机器上没有 DIN，实际渲染 **Segoe UI + 微软雅黑 UI**。内嵌的是 **Inter + Noto Sans SC**。用 `assets/font_metrics.py` 量墨迹高度：

| | 我们 | 设计稿实际 | 差 |
|---|---|---|---|
| 数字 | Inter 0.73–0.75 em | Segoe UI 0.70–0.72 em | 我们略大，不小 |
| 中文 | Noto 0.88–0.92 em | 雅黑 0.93–0.97 em | **小 5%** |

小字号（模式名 10px、标签 10–11px）下 5% 就是半像素，抗锯齿后显得糊+小，所以「明显小一截」。

**补偿**：`text.rs` 里 CJK 字号乘 `CJK_SIZE_FACTOR = 1.05`，让墨迹高度对齐雅黑（10px 雅黑 → 9.69px 墨迹；10px Noto × 1.05 → 9.67px）。ASCII 数字不补。离屏截图验证：中文明显饱满，布局没溢出。

**这是近似，不是逐像素一致。** 要完全一致只能内嵌微软雅黑（商业字体，自用可以，不能分发）。寒哥定。

### 新增工具

- `runtime/src/bin/probe.rs` —— 逐层探测（DNS / HTTPS / WSS 握手 / 凭据库 / session），`--act read` 真机只读，`--act temp=N` 下发。`cargo run --release --bin probe -- --act read`
- `HEATER_LIVE_SHOT=<png>` + `HEATER_SHOT_AFTER=<秒>` —— 真窗口连真机跑 N 秒后存图退出（`HEATER_SHOT` 是离屏 demo，两者不能同时用）
- `%APPDATA%\heater-remote\log.txt` —— 接手方写好的 `diag.rs` 之前没接上（没有 `mod diag`），现在接了，连接里程碑、下发结果、失败原因都写，自动抹凭据

### 仍待寒哥定 / 没做

- 真正改变状态的下发验证（切模式、调温、预约三步）
- 中文字体：接受 1.05 补偿，还是换内嵌微软雅黑
- 登录图形验证码（409）、pick_device 多设备、DWM 圆角 8px 非 18px —— 同前
- 本地目录 `G:\AI\WorkSpace\热水器遥控` 现已关联远端仓库，HEAD 领先 origin 三个提交，**还没推**
### 下发验证（寒哥授权随便动热水器）—— 全部真机 CONFIRMED

| 操作 | 线上指令 | 设备回报 |
|---|---|---|
| 设温 75→74→75 | `0,1,4,T` | target 跟着变，每次都推 op34 确认 |
| 切速热洗 | `0,1,1,0,2,3,4,75` | mode=3 mask=0 |
| 切回预约（三步） | `1,0,2,256,4,75` → `…,8,8,9,54,10,1,11,26,12,8,13,56` → `1,1,2,256,4,75` | mode=11 mask=1 三槽恢复 |
| 关机 / 开机 | `0,0,19,0` / `0,1` | power=false / true，预约态保留 |

**第四个 bug（真机才暴露）**：op34 推送的真实格式是 `{"Status":[…],"Id":"<deviceId>","MsgId":…}`——`Status` 在**顶层**，不是 `{"Devices":[…]}`。我上一轮脑补成嵌套结构，所有推送都被当「无状态」丢掉，所以之前永远「设备未响应」。已修并用真机帧钉了 4 个测试。

**AGENTS.md 那个坑在真机上看到了**：切到速热洗后预约寄存器立刻变成时钟（08:54→08:55、01:26→01:27）。接手方「预约存本机、确认时三步重写」的设计是对的。

`act_mode(256)` 现在会拒绝并记日志——预约只能走 `act_schedule`，`switch_mode` 会清掩码导致设备不认。

**字体最终方案**：不换字体，CJK 字号乘 1.15（寒哥：「不需要接近雅黑，大就行」）。Tauri 那版没有内嵌字体，用的是系统雅黑（商业字体，不能打包）。
---

## 2026-12-24 小满：三个 crate 合并为单 crate

安卓版不做了，`core` / `runtime` 独立成库的理由不成立，合并成一个 `heater-remote`。**结构以 `AGENTS.md`「目录」为准**；上面正文里的 `core/` `runtime/` `desktop/` 是历史记录，不再对应磁盘。

- **布局**：`src/lib.rs` 只挂 `core` 和 `runtime`（库，给两个 bin 共用）；`src/main.rs` + `app.rs` + `draw/` 等是界面 bin；`src/bin/probe.rs` 是诊断 bin。唯一一份 `Cargo.toml`。
- **引用规则**：库内 `crate::core::…`；bin 侧 `heater_remote::core::…` / `heater_remote::runtime::…`。`git mv` 保留了历史。
- **删了**：`store.rs` 的 Android 文件回退分支；`icons.rs` 的 `MINUS`/`PLUS`（预约弹窗改滑杆后没用）。
- **测试**：57 个一个没丢（lib 28 = 原 core 14 + runtime 14；desktop bin 29）。`cargo check --all-targets` 零警告。
- **`assets/check_cjk.py` 修了两个问题**：合并后它扫的 `desktop/src/` 不存在，**静默报「通过」**（漏字检查失效）；改成扫 `src/` 后又把协议层测试里的「浴室」「普通日志」当漏字。现在只扫界面层、跳过 `#[cfg(test)]`、扫不到文件时拒绝通过。`assets/check_cjk_selftest.py` 是它的六项自测，改检查器后跑一遍。
- **命令变化**：不再有 `-p`。`cargo test --release`、`cargo run --release`、`cargo run --release --bin probe -- --act read`。
- **真机验过**：probe 六层 PASS + 读状态；离屏截图；真机 GUI 连上显示实况。
