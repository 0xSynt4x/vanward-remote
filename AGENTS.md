# 热水器遥控 · 万和 E60-A7Pro-33 极简遥控

> 万和电热水器 E60-A7Pro-33（系列 A7Pro），官方 app「万和智能」预约功能混乱，自做一个 PC 遥控。
> 纯 Rust 单 crate（`heater-remote`）：协议层 + 连接层 + 纯 CPU 渲染界面（winit + softbuffer + tiny-skia）。**不要用 Tauri/WebView，不要用 GPU 渲染。**

## 当前状态（2026-12-24）

- **已可用，真机验证**：登录、状态推送、调温、切模式、预约（3 槽 + 统一温度、一条指令下发）、开关机全部在 E60-A7Pro-33 真机上验证过。
- 界面按 `design/` 设计稿实现：340×500 无边框、拖圆环调温（松手才下发一次）、7 模式纯图标 + 悬停提示、预约弹窗统一温度滑杆。
- 已知限制：图形验证码（409）未做；多设备取第一个在线/E60 设备；智慧洗写入未通过没做；Win10 窗口直角。
- 改 UI 先离屏截图自己看（`HEATER_DEMO=<state> HEATER_SHOT=<png> cargo run --release --features screenshot`），别描述不存在的东西。
- 界面加新汉字必须同步 `assets/subset.py` 的 `CJK_TEXT` 并重跑子集化，否则显示豆腐块（「明天」漏过一次）。

## 目录

单 crate，所有源码在 `src/`：

```
├─ Cargo.toml      唯一的一份；lib + 两个 bin（heater-desktop、probe）
├─ src/
│  ├─ lib.rs       库根：只挂 core 和 runtime（两个 bin 共用）
│  ├─ core/        协议层：protocol.rs 帧编解码/寄存器布局/模式表 · client.rs HTTP · store.rs 凭据库（真机验证）
│  ├─ runtime/     连接层：mod.rs 工作线程+乐观更新/确认/回滚 · ws.rs · diag.rs 日志文件
│  ├─ bin/probe.rs 诊断：逐层探测 + 真机读/下发（`cargo run --release --bin probe -- --act read`）
│  ├─ main.rs      界面壳入口（事件循环、softbuffer 上屏、重画调度）
│  ├─ app.rs       状态、动画缓动、交互逻辑
│  ├─ draw/        各部件绘制（bg 圆环 · cards · modes · power · sheets 弹窗/登录 · topbar）
│  └─ …            hit 命中区 · text 字体排版 · icons SVG 描边 · theme 令牌 · persist 预约槽本机存储
├─ assets/         内嵌字体子集（Noto Sans SC 500 + Inter，OFL）+ subset.py + check_cjk.py（+自测）
├─ .github/workflows/ci.yml  CI：漏字检查 + 零警告 check/clippy + 测试；打 tag 发 Release 附 exe
├─ design/         可交互设计稿 + 设计说明 + 图标集
├─ docs/           protocol.md 逆向文档、设计需求.md（历史需求稿）、screenshots/ 成品截图
└─ reference/      官方 app JS / H5 控制页（版权代码，不入库，.gitignore 排除；照 docs/protocol.md 自取）
```

- 🔴 **引用规则**：`src/lib.rs`、`src/core/`、`src/runtime/` 内部互相用 `crate::core::…`；`main.rs` 及其模块（app/draw/hit/…）、`bin/probe.rs` 用 `heater_remote::core::…` / `heater_remote::runtime::…`。
- **构建/测试** `cargo test --release`；正式运行 `cargo run --release`。提交前过三关（CI 同款）：`python assets/check_cjk.py`、`cargo check --all-targets --features screenshot` 零警告、`cargo clippy --all-targets --features screenshot -- -D warnings`。改了 check_cjk.py 再跑 `python assets/check_cjk_selftest.py` 六项全 OK。
- **调试日志** `%APPDATA%\heater-remote\log.txt`（凭据已抹除）。
- **调试别和桌面 app 同时登一个号**——万和单账号单会话，会互相顶掉。用家庭成员小号调试。
- session 存 Windows 凭据管理器（`keyring` 3 必须开 `windows-native` feature，否则静默走内存 mock）。

## 协议（全部在真服务器/真机上验证过）

**HTTP** 全是 `x-www-form-urlencoded` POST，host `https://rubyuserapi.vanward.com`。响应键名首字母大写。
- 登录 `/api/user/login` `{mobile,password,code}` 密码明文。401 body 是裸 JSON 字符串，409 = 图形验证码（未做）。
- 设备在**家庭**下：`userGetFamilyList` → `userGetFamilyDeviceDetailList {familyId}`。
- 🔴 **`/api/user/autoLogin {uuid,token,version}` 必须在连 WebSocket 之前调**，否则 socket 回 `Error 1102`。
- 🔴 **控制走 HTTP**：`/api/user/sendCtrlCommandToDevice {uuid,token,deviceId,command}`，`command` = 稀疏 `idx,val,idx,val`。**成功回 200 空 body**。

**WebSocket** `wss://rubyusercomet.vanward.com:2301/ws`，帧 = `[op:1B][len:4B BE][JSON]`。只用来**读**状态。
- 连上 → 等 0.8s → op0 `{"Id":uuid,"Token":token}` → 回 `{"Code":0,"Devices":[{DeviceId,Status,…}]}`（登录回应就带状态）。**别发 op3、别在登录前发心跳**。op34 = 状态推送。心跳 op10 60s 一次。

## 🔴 两套寄存器布局 —— 整个项目最大的坑

热水器**报状态**用 P 布局（40 长），**收指令**用 Q 布局（稀疏对）。官方页面内部用 `jA` 把 P 置换成 Q。**拿 P 数据直接写 = 指哪儿都不对**，曾因此关了寒哥三次机。

**P（读）**：`[1]` 开关 · `[2]` 16=保温/1-3=加热/0=待机 · `[3]` 预约位 bit0/1/2=槽1/2/3，bit4=预约功能开 · `[4]` 模式码（11=预约中） · `[6]` 设温 · `[7]` 当前温（实测值，无上下限，冬天进水 5℃ 就报 5） · `[12,13][14,15][16,17]` 预约 1/2/3 时,分 · `[18]` 剩余热水% · `[25]` 新鲜度

**Q（写）**：`0` 开关 · `1` 预约位 · `2` 模式 · `4` 温度 · `[8,9][10,11][12,13]` 预约 1/2/3 时,分 · `19` 到温即关

**模式表**（写=`2,<code>`，读 `[4]` 回同码）：普通 1(42,可调) · 瀑布洗 12(80) · 速热洗 3(42,可调) · 健康浴 10(80) · 省电浴 32(45) · 峰谷节能 4(42,可调) · 预约 256(75) · **智慧洗 40 未通过**（切了没反应，写时不带温度）
- 用户可设温度 **35–75**；固定模式写 **80**（不能被 clamp 砍掉）。当前水温是实测值，**显示时不要按 35–75 裁剪**。
- 切模式：`0,1,1,0,2,<code>,4,<temp>`（智慧洗不带 `4,temp`）
- 开预约槽：`1,<mask>,2,256,4,<temp>[,8,h,9,m…]`；改时间（槽必须关着）：`8,h,9,m`
- 关机 `0,0,19,0` · 开机 `0,1` · 设温 `0,1,4,T`

## 关于「预约每次打开都不一样」

预约是**绝对时刻**，存在 `[12..17]`。但**只在预约模式（P[4]=11）下可读**；切回普通模式，热水器把这几个寄存器回收存当前时钟，所以看到的「时间」跟着分钟走。官方 app 不区分，所以混乱。**新界面在非预约模式下应隐藏预约栏。**

## 待办

- [ ] 智慧洗（40）写入格式
- [ ] 图形验证码（409）输入
- [ ] 多设备手动选择
- [ ] 其他型号/家电适配（等有设备验证，欢迎 PR）
