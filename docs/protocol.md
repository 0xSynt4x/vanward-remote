# 万和智能 app 通讯协议逆向方法

记录怎么从「万和智能」app 里把热水器控制协议挖出来——方法可复现，万和哪天改协议，照这个流程再走一遍。
日期：2026-12-24。目标机型：E60-A7Pro-33（系列 A7Pro），app 版本 3.0.0。

## 0. 总览

| 步骤 | 做什么 | 关键发现 |
|---|---|---|
| 1 | 从手机拉 APK，解包读 JS | 它是 Cordova 套壳，逻辑全在 JS 里，不用反编译 |
| 2 | 用真实账号登录，拿真数据对照 | 字段名大小写、设备在家庭下、socket 要先 autoLogin |
| 3 | 下载云端 H5 控制页，读写入逻辑 | 读写两套寄存器布局——所有坑的根源 |
| 4 | 在真机上做标记探测验证 | 确认映射 |

没用上的路：抓包（app 不信任用户 CA，Android 7+ 不 root 抓不了）、`run-as`（app 不可调试）、WebView 远程调试（release 版没开）。

## 1. 拉 APK、解包

```powershell
$pkg = 'com.vanwardsmart.rubyapp'
adb shell pm path $pkg   # 拿到 base.apk 路径（路径里的 == 是目录名的一部分，别动）
adb pull '<上面那个路径>' base.apk
```

APK 就是个 zip，不用 apktool/jadx。解开看：`classes.dex` 只有 21 KB（壳），
`assets/www/build/main.js` 有 8.9 MB（全部业务逻辑）。它是 Cordova（Ionic）套壳，读 JS 就行。

## 2. 读 8.9 MB 的单行 JS

文件是 webpack 打包的一行。按关键词取偏移再切窗口读：

- 搜中文 UI 字样定位功能（`预约`、`速热洗`、`储水新鲜度`），比猜函数名快
- 看错误分支比看成功分支有用

关键结论：

| 要找的 | 搜什么 | 结论 |
|---|---|---|
| 服务器地址 | `PROXYURL\s*[:=]` | `https://rubyuserapi.vanward.com` |
| 登录 | `api/user/login` | 表单 POST，`{mobile,password,code}`，密码明文，401 回裸字符串 |
| 设备列表 | `httpsGetUserBindDevices=function` | 设备可能在家庭下，要走 `userGetFamilyList` → `userGetFamilyDeviceDetailList` |
| autoLogin | `httpsAutoLogin=function` | 连 socket 前必须调，否则 `Error 1102` |
| 帧格式 | `sendMessages=function` | `[op:1B][len:4B 大端][JSON]` |
| socket 登录 | `case i\.a\.TESTINGCONNECT` | 连上后 1s 发 op0 `{Id:uuid,Token:token}` |
| 状态机 | `connectWebSocket=function` | onopen → TESTINGCONNECT → 发登录；心跳 60s 后才发 |
| 键名转换 | `transformKeys=function` | 服务器键名首字母大写（PascalCase） |

## 3. 拿真数据对照

静态读 JS 只能知道大概，字段名大小写、家庭层级、错误体格式全靠真服务器验证。

原则：密码只在本机输入，token 存系统凭据管理器；调试输出把 token/uuid 抹掉。

第一次对照发现：

1. `getUserBindDevices` 返回空——热水器在家庭下，不在「我」名下
2. 键名是 PascalCase（`DeviceId`、`Product`），不是 JS 里看到的小写
3. 设备的 `Series` 是 `A7Pro`，`ctrlPageUrl` 是空的——控制页是云端 H5，不在 APK 里

WebSocket 握手的坑（按顺序）：

- 直接发登录 → `Error 1102` + reset。原因：没调 autoLogin。token 一样，但这一步在服务器上「激活」了 socket 权限
- 心跳先发 → 直接 reset。原因：心跳是登录后 60s 才发
- 发 op3 查状态 → reset。不需要发，登录回应里就带状态，之后 op34 推

## 4. 云端 H5 控制页

APK 里的 JS 只有壳，热水器的具体控制逻辑（模式表、寄存器布局）在云端下发的网页里：

```
POST /api/user/getProductCtrlPage
  uuid, token, productId=<pid>
→ { Code:200, Data:{ FileUrl, Version, FileMd5 } }
```

pid 从设备列表的 `Product.Pid` 来。H5 是单文件、单行 JS，同样切窗口读。

最关键的一段是 P→Q 置换函数：设备报的数组是 P，页面内部转成 Q 再操作，所有写入都在 Q 空间。文件里没有逆变换——只读 APK 永远搞不清写入。

H5 里还要找：模式表（`modeList`）、发送函数（`postMessage2` → `httpsSendCtrlCommandToDevice`，HTTP POST，`command=A.toString()`）、切模式/预约/开关机的组包函数。

重要发现：H5 不走 WebSocket 发指令，走 HTTP `/api/user/sendCtrlCommandToDevice`，`command` 是稀疏的 `idx,val,idx,val`。成功回 200 空 body。

适配其他型号就是这一步：用该型号的 productId 下载它的 H5，解析 modeList 和置换函数。

## 5. 真机验证：标记探测

读完 H5 还不放心（H5 说的是「页面发什么」，不一定是「固件怎么收」），在真机上做标记探测：
发 `Status[i] = 100+i`，看 100+i 最后出现在读回来的哪个位置，逐个确认写索引→读索引映射，与 H5 置换对上才算数。

探测前曾拿读出来的数组直接改一位写回去，热水器把它当「完整目标状态」重新解释——关了三次机、清了两次预约。这是整个项目最贵的一课。

探测的正确姿势：

1. 一次只改一个位置，用不可能和真实值混淆的标记值
2. 先原样回发确认通道（echo 不变 = 通道干净）
3. 改完立刻读回，别等推送（重新登录读最可靠）
4. 固定模式温度 80 不能被 `clamp(35..75)` 砍掉

## 6. 协议速查（E60-A7Pro-33）

### HTTP（全部 x-www-form-urlencoded，host `rubyuserapi.vanward.com`，键名 PascalCase）

| 接口 | 参数 | 说明 |
|---|---|---|
| `/api/user/login` | `mobile,password,code` | 401 回裸字符串；409 要图形验证码 |
| `/api/user/autoLogin` | `uuid,token,version` | 连 socket 前必调 |
| `/api/user/v1/userGetFamilyList` | `uuid,token` | 家庭列表 |
| `/api/user/v1/userGetFamilyDeviceDetailList` | `uuid,token,familyId` | 家庭下的设备 |
| `/api/user/getProductCtrlPage` | `uuid,token,productId` | H5 地址 |
| `/api/user/sendCtrlCommandToDevice` | `uuid,token,deviceId,command` | 控制，`command=idx,val,idx,val` |

### WebSocket（只读状态）

`wss://rubyusercomet.vanward.com:2301/ws`，帧 `[op:1B][len:4B BE][JSON]`。
连上 → 等 0.8s → op0 `{Id:uuid,Token:token}` → 回 `Code:0, Devices[{DeviceId,Status}]`。op34 推状态。心跳 op10 每 60s。

### 寄存器

P（读，40 长）：`[1]`开关 · `[2]`状态（16 保温 / 1-3 加热 / 0 待机）· `[3]`预约位（bit0-2=槽1-3，bit4=预约功能开）· `[4]`模式（11=预约中）· `[6]`设温 · `[7]`当前温 · `[12-17]`预约时分 · `[18]`剩余热水 · `[25]`新鲜度

Q（写，稀疏对）：`0`开关 · `1`预约位 · `2`模式 · `4`温度 · `[8,9][10,11][12,13]`预约时分 · `19`到温即关

指令：开机 `0,1` · 关机 `0,0,19,0` · 设温 `0,1,4,T` · 切模式 `0,1,1,0,2,code,4,T` · 开预约 `1,mask,2,256,4,T` · 改时间 `8,h,9,m`（槽须关）

模式表：普通 1/42、瀑布洗 12/80、速热洗 3/42、健康浴 10/80、省电浴 32/45、预约 256/75、智慧洗 40、峰谷节能 4/42

## 7. 踩坑清单

- 别拿读到的数组改一位就写回去——P/Q 两套布局，会关机
- autoLogin 不是可选的——没它 socket 回 1102
- 别在登录前发心跳、别发 op3
- 成功响应可能是空 body（`sendCtrlCommandToDevice`）
- 错误体可能是裸 JSON 字符串（登录 401）
- 设备在家庭下，`getUserBindDevices` 空是正常的
- 预约寄存器在非预约模式下被固件当时钟用——显示时要隐藏
- 单账号单会话：两个客户端同时登会互相顶掉
