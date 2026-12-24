# 热水器遥控 · 万和 E60-A7Pro-33 极简遥控

> 寒哥家的万和电热水器 E60-A7Pro-33（系列 A7Pro），官方 app「万和智能」预约功能混乱，自做一个只管这一台机器的遥控。
> Rust 核心（协议层，完成）+ 界面（**等寒哥拿回专业设计稿后按稿重写**）。

## 🔴 当前状态与规矩（2026-12-24）

- **界面不要动**。寒哥对自建的 Tauri 界面不满意（「槽点太多」「连退出都有两处」「我描述的发光根本没渲染」），正在找专业设计。**拿到设计稿后按稿用 Rust 原生 UI（egui）重写**——寒哥明确要 Rust 画界面，**不要再用 Tauri/WebView**。
- 🔴 **别抢跑**：寒哥说「搬迁收尾」就只做搬迁收尾，别顺手决定重写。改 UI 前先截图自己看，别描述不存在的东西。
- **现在能用的成品** `热水器遥控.exe`（Tauri 版，界面旧但功能全，8.1MB）。桌面有快捷方式。**它的源码已删**，只剩 exe；要改就等设计稿重写。
- **`设计需求.md`** —— 给设计师的功能说明，和 exe 放一起。

## 目录

```
G:\AI\WorkSpace\热水器遥控\
├─ 热水器遥控.exe     现在能用的成品（旧 UI）
├─ 设计需求.md         给设计师的
├─ AGENTS.md           本文件
├─ Cargo.toml/.lock    workspace（目前只有 core）
├─ core/               Rust 协议库：登录、设备、WebSocket 读、HTTP 写、模式表 —— 14 测试全过，真机验证
└─ reference/          协议逆向的原始依据（万和改协议时回来查）
   ├─ vanward-app-3.0.0-main.js                 官方 app JS bundle
   └─ vanward-ctrl-page-E60-A7Pro-33-v1.0.9.html 云端 H5 控制页（写入格式全在这）
```

- **构建/测试** `cargo test -p heater-core`。
- **调试日志**（旧 exe）设环境变量 `HEATER_LOG=1` 再启动，写到 `%TEMP%\heater-ws.log`。
- **看界面**：`PrintWindow` 抓的是缓存不可信；用 UI Automation 读 DOM：`AutomationElement::FromHandle($p.MainWindowHandle)` + `FindAll(Descendants, TrueCondition)`，按钮用 `InvokePattern`。
- **调试别和桌面 app 同时登一个号**——万和单账号单会话，会互相顶掉。寒哥有第二个账号（家庭成员）专给我调试用。
- 登录由寒哥自己输，密码不经过我。session 存 Windows 凭据管理器（`keyring` 3 必须开 `windows-native` feature，否则静默走内存 mock）。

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

- [ ] **按设计稿用 egui 重写界面**（等寒哥）
- [ ] 智慧洗（40）写入格式
- [ ] Android APK（需 JDK17 + SDK/NDK）
- [ ] 定时任务
