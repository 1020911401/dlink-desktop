# DiLink 5.0 Desktop for BYD Song Pro 2022

用 Rust（egui / eframe）写的车机桌面（launcher）原型：界面按比亚迪 **DiLink 5.0** 风格重做，
车控/车辆数据接口参考 **迪粉桌面 / BYDAuto OpenAPI** 的思路——统一走 `autoservice` 的
`service call` 读取，桌面层只依赖 `VehicleSource` trait。

![home](shots/home-dark.png)

## 目录

```
crates/
  dlink-signals/   数据模型 VehicleState、VehicleSource trait、MockSource（模拟宋 Pro DM-i）、
                   AdbSource（经 adb shell 读 service call autoservice）、地址表与 Parcel 解析
  dlink-probe/     车机端 / PC adb 端信号探测小工具
  dlink-bridge/    车机 shell 身份桥：读 autoservice → 127.0.0.1:45678 TCP 给 APK
scripts/           build_apk.py（无 Gradle 打包 APK）、deploy_car.sh（推 probe/bridge/APK 并启动）
  dlink-desktop/   egui 桌面：theme（画布/图标/配色）、chrome（状态栏/Dock/Toast）、
                   home / vehicle / apps 三个页面
shots/             渲染出的截图（home-dark / vehicle-dark / apps-dark / home-light / home-adb-offline）
```

## 构建（本机）

本机没有 MSVC `link.exe`，已配置成 mingw-w64 工具链：

- 项目目录已 `rustup override set stable-x86_64-pc-windows-gnu`
- `.cargo/config.toml` 指定 `linker = D:/WinRust/binutils/mingw64/bin/gcc.exe`
- 每次执行命令前 `export PATH="/d/WinRust/binutils/mingw64/bin:$PATH"`

```bash
cd /c/Users/z/projects/dlink-desktop
export PATH="/d/WinRust/binutils/mingw64/bin:$PATH"
cargo build -p dlink-desktop
cargo test  -p dlink-signals -p dlink-probe      # 10 个测试
```

## 运行

```bash
# PC 模拟（模拟宋 Pro DM-i 行驶/充电/空调/车门）
cargo run -p dlink-desktop --release

# 读真车（先 adb connect，见下）
cargo run -p dlink-desktop --release -- --source adb --serial 192.168.43.1:5555

# 离屏出图（渲几帧后保存 PNG 并退出）
cargo run -p dlink-desktop --release -- --shot shots/home.png --page home --theme dark --at 21:38 --sim 12
```

| 参数 | 说明 |
|---|---|
| `--source mock\|adb\|device\|bridge` | 数据源：`adb`=PC 经 adb shell；`device`=本机 service call；`bridge`=连 127.0.0.1:45678（车机 APK 默认） |
| `--serial S` | adb 序列号 / `IP:5555`；不传则用默认设备 |
| `--protocol can\|canfd` | 强制地址表；默认读 `ro.car.protocol`，读不到用 CAN |
| `--page home\|vehicle\|apps\|settings` | 启动页 |
| `--theme dark\|light\|auto` | 主题；`auto` 18:00–06:00 深色 |
| `--at HH:MM` | 固定状态栏时钟（截图用） |
| `--sim 秒` | 启动前快进模拟，让数据动起来 |
| `--shot 路径 [--shot-wait 帧数]` | 截图后退出 |
| `--size 1920x1080` / `--fullscreen` | 窗口大小 / 无边框全屏（车机用） |
| `--max-seconds N` | N 秒后自动退出（跑稳定性测试） |
| `--list-signals` | 打印内置信号地址表后退出 |
| `--version` | 打印版本 + 构建短 sha（如 `dlink-desktop 0.1.0 (dccf386)`）后退出 |
| `--check-update` | 命令行检查 GitHub 最新 Release（打印 `latest=… newer=… url=…`）后退出 |

### 键盘 / 触控

| 操作 | 功能 |
|---|---|
| 点击 Dock | 主驾/副驾温度 ±0.5℃、空调、风量循环 1–7、自动、内循环、除雾、座椅加热 0–3、车辆/导航/音乐/应用、Home |
| 点击快捷场景 | 一键清凉 / 一键温暖 / 小憩模式 / 洗车模式（真实改 AC 状态） |
| 点击应用卡 | 提示"正在打开 xxx"（Android 端接 Intent，见下） |
| `1` `2` `3` | 桌面 / 车辆 / 应用页 |
| `←` `→` | 主驾温度 −/+ 0.5℃ |
| `↑` `↓` | 风量 ±1 档 |
| 空格 / `N` / `P` | 播放暂停 / 下一首 / 上一首 |
| `T` | 主题：深色 → 浅色 → 自动 |
| `C` / `D` / `F` | 插拔充电枪 / 主驾车门 / 前风挡除雾（模拟） |
| `S` / `Esc` | 保存截图到 `%TEMP%` / 退出 |

当前数据源为 ADB 时，所有车控点击只提示「只读数据源」，不会下发（见「真车路径」）。

## 车控接口层：BYD `autoservice`

DiLink 把车辆属性暴露在 binder 服务 `autoservice`（描述符 `android.gui.BYDAutoServer`）：

```text
service call autoservice 5 i32 <device> i32 <feature-id>   # 读 int
service call autoservice 7 i32 <device> i32 <feature-id>   # 读 float
```

内置地址表（`crates/dlink-signals/src/byd.rs`，来自公开的实车抓包研究，**未在本车验证**）：

| 协议 | 信号 | device | feature-id | 类型 |
|---|---|---|---|---|
| CAN | 电量 SOC | 1014 | `1033543720` (0x3D9AA028) | float % |
| CAN | 纯电续航 | 1014 | `1033203771` (0x3D95703B) | int km |
| CAN | 充电状态 BMS | 1009 | `876611608` (0x34400818) | int，1=充电中 |
| CANFD | 电量 SOC | 1014 | `1246777400` (0x4A505038) | float % |
| CANFD | 纯电续航 | 1014 | `1246765118` (0x4A50203E) | int km |
| CANFD | 剩余电量 | 1005 | `882901008` (0x34A00010) | float kWh |
| CANFD | 充电状态 BMS | 1009 | `876609560` (0x34400018) | int，1=充电中 |

`service call` 的 Parcel 回复格式 `0x00000000: <status> <word0> <word1> ...` 由
`parse_parcel_words / reply_i32 / reply_f32` 解析，status≠0 或异常 Parcel 一律拒收（有单测）。

### 探测 / 验证真车信号

```bash
ADB=/c/Users/z/projects/phone-agent/tools/platform-tools/adb.exe
$ADB connect <车机IP>:5555                 # 无线 ADB，首次车上会弹「允许调试」
cargo run -p dlink-probe -- --serial <车机IP>:5555          # 自动读 ro.car.protocol 并试地址表
cargo run -p dlink-probe -- --serial <车机IP>:5555 --all    # CAN + CANFD 两张表都试
cargo run -p dlink-probe -- --print-commands                # 只打印要执行的命令
```

也可以把 `dlink-probe` 交叉编译成 `aarch64-linux-android` 推到车机上以 shell 身份跑
（`adb push dlink-probe /data/local/tmp/ && adb shell chmod +x /data/local/tmp/dlink-probe && adb shell /data/local/tmp/dlink-probe`）。

`dlink-probe` 输出每行「协议 / id / device / tx / feature-id / 值 / 说明」，末尾给出 SOC/续航/剩余电量/充电 汇总。

### 桌面读真车

```bash
export PATH="/c/Users/z/projects/phone-agent/tools/platform-tools:$PATH"
adb connect <车机IP>:5555
cargo run -p dlink-desktop --release -- --source adb
```

`AdbSource` 每 2 秒轮询一次（每条信号起一个 adb 进程），读不到时界面显示红点「离线」，
保留上次值；`fuel_valid=false`、`battery_kwh_valid=false` 时界面显示「—」而不是假数据。

## 上车（车机端运行）

车机侧三件套（都在 `target/aarch64-*`，不依赖 Android SDK / Gradle）：

| 产物 | 说明 |
|---|---|
| `dist/dlink-desktop.apk` (4.9 MB) | Rust NativeActivity APK（`com.dlink.desktop`，`lib/arm64-v8a/libdlink_desktop.so`，无 Java 代码）。界面与 PC 版同一套代码，全屏横屏，默认数据源=`Bridge`（127.0.0.1:45678） |
| `target/aarch64-unknown-linux-musl/release/dlink-bridge` (0.5 MB) | 静态 ELF，**以 adb shell 身份**运行时直接 `service call autoservice`，把值挂到本机 TCP 45678 给 APK 读（APK 是 app UID，常被 SELinux 拦） |
| `target/aarch64-unknown-linux-musl/release/dlink-probe` (0.45 MB) | 静态 ELF，一次性探测地址表 |

```bash
# 构建
export PATH="/d/WinRust/binutils/mingw64/bin:$PATH"
cargo build -p dlink-probe -p dlink-bridge --release --target aarch64-unknown-linux-musl
cargo build -p dlink-desktop --release --target aarch64-linux-android --features android
python scripts/build_apk.py            # 用 phone-agent 的 aapt2/zipalign/apksigner + JDK17 打包
# 推上车（<车机IP> 与电脑同网段，首次连接在车机上点「允许调试」）
bash scripts/deploy_car.sh <车机IP> all
```

`deploy_car.sh` 做的事：`adb connect` → push+运行 `dlink-probe --all`（确认真实地址）→ push+后台起 `dlink-bridge`（`--ready-file` 写就绪行）→ `adb install -r` APK → `am start -n com.dlink.desktop/android.app.NativeActivity` → 抓 logcat。

APK 内 UI 若显示「车桥未连接」：进「应用 → 桌面设置 → 数据源」点「演示模拟」即可纯界面演示；点「车机信号」重连 bridge。
建议「应用 → 桌面设置」里切换主题/数据源；本机桥接成功时首页右上胶囊显示 `车桥 · CAN · 本机` 绿点。

### 工具链事实（本机）

- NDK r27c：`D:/android/android-ndk-r27c`（`.cargo/config.toml` 已配 clang 链接器与 `CC_aarch64_linux_android`）
- aarch64 musl 静态二进制：`[target.aarch64-unknown-linux-musl] linker = "rust-lld"`（rustc 自带 lld + musl 自举，不需要 NDK）
- APK 打包不需要 Gradle：`scripts/build_apk.py` 复用 `C:/Users/z/projects/phone-agent/tools/build/toolchain`（aapt2 / zipalign / apksigner.jar / android.jar API28 / JDK17）
- Android 入口：`lib.rs` 的 `#[no_mangle] extern "C" fn android_main(AndroidApp)`，eframe 开 `android-native-activity` feature，manifest `android.app.lib_name=dlink_desktop`

## 启动 / 唤醒

- **冷启动**：`[dlink] init+first frame ready in X ms (incl. bg bake)` 在首帧打印（PC release 实测见下）；车机用 `bash scripts/deploy_car.sh <IP> launch`（`am force-stop` → `am start -W` 的 TotalTime/WaitTime + logcat）
- **TTFF 拆分**：字体加载 → `App::new_with_ctx` 建状态 → 首帧烘焙（`[stats] bake … in Y ms`，仅当 `DLINK_STATS=1`）
- **休眠/后台回来**：帧间隔 `> 5s` 判为唤醒（`[dlink] wake after N s sleep`）→ 清掉 toast/应用高亮/未完成滑动，跳过切页动画，`anim_until = t+1.5` 立刻全速重绘 1.5s；媒体进度最多前进 2s（`raw_dt.min(2.0)`）、模拟时钟 `dt` 上限 0.1s、车速/电量缓动不会跳变
- **GL 上下文**：eframe 0.38 `glow` 在 `Suspended` 时只丢 window + surface、保留 EGL context（`on_suspend` 把 context 置为 non-current），`Resumed` 重建 surface 并复用原 context → 烘焙背景纹理不丢；这部分读 eframe 源码确认，**未在车机上实测**
- **开机自启**：普通 APK 不自启；`deploy_car.sh home`（HOME 变体 + `cmd package set-home-activity`）后系统按 HOME 启动我们
- **测试**：`ui_logic.rs` 的 `long_sleep_wake_resets_transient_state_and_does_not_jump`（600s 间隔帧）验证唤醒逻辑

## 视觉：Apple Liquid Glass 风格（深/浅双主题）

- **配色（`theme.rs` Palette）**：深色 = 深靛蓝底 `#0B0D18→#04050A` + 蓝/紫/粉/青 4 团氛围光斑（烘焙底图里做径向光晕），卡片 = 白色 8% 玻璃 + 18% 白边 + 上沿 64px 渐隐高光；浅色 = 浅灰蓝底 + 柔彩光斑，卡片 = 白 85% 玻璃 + 柔和大阴影；强调色用苹果系统色（`#0A84FF/#30D158/#FF9F0A/#FF453A/#5E5CE6/#64D2FF/#BF5AF2`）
- **图标**：应用/场景图标改成 **圆角方形（连续圆角）双色纵渐变徽章** + 顶部高光胶囊 + 亮边 + 白色图形（`Cv::app_badge`）
- **控件**：圆按钮 = 玻璃面 + 细白边 + 激活态蓝色光晕（`icon_button`）；Toast 用不透明玻璃；空调面板 `pal.sheet()` 不透明底 + 白边
- **字体**：PC 预览优先加载 **苹方 PingFang SC**（`C:/Users/z/AppData/Local/Microsoft/Windows/Fonts/PingFangSC-Regular.otf` / `-Semibold.otf`），缺失则回退微软雅黑 / Android 系统字体（车机不随包分发苹方）
- **地图**：暗色地图砖块 + 白 7% 街区 + 白 18% 主干道 + 蓝色河道（含「澜沧江」「宣慰大道」路名）+ 亮蓝路线/车标

## 首页布局（对齐 DiLink 5.0 / DiLink 100 的三层信息结构）

参考 DiLink 5.0「壁纸/地图桌面 + 三层信息（左竖排快捷栏 / 中部卡片 / 顶部状态栏）+ 底部 Dock + 零层级空调」的做法，首页从 7 卡仪表盘收敛为 **1 个大卡 + 2 个卡 + 左竖栏**：

| 区域 | 位置（1920×1080 设计稿） | 说明 |
|---|---|---|
| 左侧竖排快捷栏 | (24,96,92,834) | 导航 / 音乐 / 电话 / 车辆 / 应用 / 设置，图标+文字，当前页高亮 |
| 导航大卡 | (136,96,1084,834) | 整幅地图（规则街区/主干道/河道/公园 + 路线 + 车标呼吸光圈）+ 左上「导航」胶囊 + 右上 ETA 胶囊 + 底部 ETA 条（24 分钟 / 9.8 公里 · 途经 宣慰大道 / 景洪市人民医院 / 预计到达） |
| 音乐卡 | (1244,96,636,414) | 封面 256、歌名、歌手·专辑、进度条（可点/拖）、上一首/播放/下一首/播放列表、播放中均衡器 |
| 天气·车况卡 | (1244,530,636,400) | 天气（晴 18°）| 电量环（含充电呼吸光晕）+ 纯电续航 + 状态 chip | 综合续航、燃油条、电池/瞬时功率 chip |
| 底部 Dock | (40,950,1840,108) | 主驾温度 −/＋（点数字开空调面板）、空调、自动 ｜ 车辆/导航/Home/音乐/应用 ｜ 副驾温度 −/＋ |
| 空调面板（零层级弹层） | (196,470,1528,456) | 点主/副驾温度打开：主/副驾温度、风量 1–7 档、自动/内循环/除雾、主/副驾座椅加热 0–3、4 个快捷场景；点面板外 / 再点温度 / Esc 收起；打开时 Dock 压暗仍可点、左右滑动不切页 |

其余内容迁移：胎压/车门/车窗/行程在「车辆」页；12 个应用在「应用」页；外观（主题/强调色）、数据源、保电设置、默认应用、近 7 天能耗在「设置」页（page 3）。调试开关：`DLINK_DEMO_PANEL=1` 启动即展开空调面板。

**BYD 原生底栏避让（`bottom_inset`）**：车机上 BYD 自带的底部系统栏（返回/主页/多任务/相机/空调 OFF…）是系统窗口，盖在我们 Dock 上面、第三方桌面藏不掉。`dlink.conf` 的 `bottom_inset=N`（设计像素，按 1080 高换算；**车机默认 90**、PC 0，环境变量 `DLINK_BOTTOM_INSET` 可覆盖，上限 300）会把整页等比缩进 `1080-N` 的高度、底部条涂背景色 → Dock 抬到系统栏之上（`app.rs::usable_rect`）。位置对不齐就改这个值：填 0 关闭、被测到挡多少就填多少。

**卡片式打开 App（`app_bounds`）**：`dlink.conf` 的 `app_bounds=宽x高`（真实像素，如 `1200x760`，空=全屏；环境变量 `DLINK_APP_BOUNDS`）→ 在桌面点地图/音乐时走 `launcher::launch_package_in_card`（`ActivityOptions.makeBasic().setLaunchBounds(Rect)` 居中卡片 + `startActivity(intent, bundle)`）；车机 ROM 没开 freeform 时系统会忽略 bounds（仍全屏），失败自动回退普通 startActivity。**车机上调参不用改 APK**：`adb shell "echo bottom_inset=120 > /data/local/tmp/dlink_ui.conf"`（每行 key=value，覆盖 dlink.conf；`bottom_inset` / `app_bounds` / `anim_fps` 等都行），重启应用生效。

**首页真实数据来源（bridge）**：地图壁纸模式下**轻点地图卡片**（除右上切换钮）→ 打开默认地图 App（`launch_map`，如高德地图车机版）；音乐卡在 bridge 行带 `mt/ma/mp/mpos` 时显示车机**真实媒体**（`dumpsys media_session` 抓的 歌名/艺人/播放中/位置，总时长未知显示 `--:--`、进度条不可拖），上一首/播放/下一首走 bridge 的 `media next|prev|toggle`（`input keyevent 87/88/85`）；bridge 没带媒体字段时回落到内置演示歌单。

## 设置页（page 3）

| 卡片 | 内容 |
|---|---|
| 外观 | 主题三态（深色/浅色/自动）、6 个强调色预设 + 「自定义」（12 色相 × 鲜艳/柔和，点色块立即生效，写 `dlink.conf` 的 `accent=`） |
| 数据源 | 演示模拟 / 车机信号切换 + 「应用内直连」+ 状态行（模拟时显示「模拟中」，车机时显示在线/离线） |
| 保电设置 | 智能/强制保电、目标 SOC 25–70%（−/＋ 5% 步进，另有可点/可拖的滑条，拖动时每档只下发一次指令） |
| 默认应用 | 默认地图 / 默认音乐 循环切换（Dock 与磁贴共用）+ 「设为默认桌面」/「取消默认桌面」+ 当前默认桌面状态 |
| 近 7 天能耗 | 7 根柱 + 今日高亮和「今天」标注、日均虚线 + 表头「日均 x.x」 |

### 应用内直连车机数据（`link.rs`）

设置页「数据源」里的 **应用内直连** 按钮：app 进程自己跑 `service call autoservice`（`Shell::local()`，不在 bridge/adb 里）探测一次 SOC——成功就把数据源切到 `SourceKind::OnDevice`（标签「车机 · CAN/CANFD」），失败把原因写回按钮下方那行（并在 toast 提示改用车机桥）。

- 现实约束：app UID（u0_aXXX）调 `autoservice` 在多数 DiLink 固件会被拒（`BYDAUTO_*_GET` 是 signature 级，或 SELinux 不让 app 执行 `service`）。这段逻辑**不保证**能直接读到，只是把「能不能直连」当场验出来，能连就零依赖、连不上就照旧用 `dlink-bridge`（shell 身份）。
- 探测在后台线程（`mpsc` + `poll_link()` 每帧 try_recv），不卡 UI；`Shell` 可注入（`direct_connect_with(shell)`）便于用假 `service` 脚本单测（`tests/link.rs` 5 例）。
- 没做：在 app 里起 `dlink-bridge`（它本来就是要 shell 身份，app 拉起来也一样被 SELinux 拦）。

### 权限引导（`link::guide_panel`）

设置页「数据源」卡片第 4 个按钮 **权限引导**：弹层给出 4 步 + 状态 chips + 直达按钮。

| 元素 | 实现 |
|---|---|
| 状态 chips | `launcher::adb_enabled()` / `wireless_adb_enabled()`：JNI 读 `Settings$Global.getInt(contentResolver, "adb_enabled" / "adb_wifi_enabled", -1)` → 已开启 / 未开启 / 读不到（旧系统） / 未检测 |
| 「打开开发者选项」 | JNI `Intent(android.settings.APPLICATION_DEVELOPMENT_SETTINGS)` + `FLAG_ACTIVITY_NEW_TASK`（`launcher::open_developer_settings`） |
| 「本应用详情」 | JNI `Intent(android.settings.APPLICATION_DETAILS_SETTINGS, data=package:com.dlink.desktop)`（权限/默认桌面都在这里） |
| 「重新检测」 | 重新读两个开关；「关闭」/Esc/点遮罩关闭 |
| 步骤 | 1 开开发者选项（连点版本号 7 次）→ 2 开 USB/无线调试 → 3 手机 Termux 跑 `phone_install_car.sh`（shell 身份起 dlink-bridge）→ 4 回来点「车机信号」看右上角「车桥 · CAN · 本机」绿点 |

**默认桌面（HOME）**：`launcher::open_home_settings()`（`Intent android.settings.HOME_SETTINGS`，失败退 `MANAGE_DEFAULT_APPS_SETTINGS`）打开系统「主屏幕」选择页——app 不能自己把自己设成默认 HOME；`is_default_home()` 用 `PackageManager.resolveActivity(ACTION_MAIN + CATEGORY_HOME)` 比包名显示「当前默认桌面：本应用 / 其他」；「取消默认桌面」先 `clearPackagePreferredActivities("com.dlink.desktop")` 再打开选择页让用户改选（Android 10+ 该 API 可能失效，此时仅打开选择页）。原生桌面在设为 HOME 后不再启动，但 **BYD 自带的底部控制条属于系统窗口，第三方桌面无法隐藏**（全屏 immersive 只隐藏 AOSP 状态栏/导航栏）。

**为什么不「一键授权」**：`BYDAUTO_*_GET` 是 BYD 签名级权限，只能 BYD 签名/系统应用拿到；普通 app 既不能 `requestPermissions` 也不能 SELinux 绕过。能做的只有把系统开关状态读出来 + 把用户送到对应系统设置页。`DLINK_DEMO_GUIDE=1` 启动即开弹层（截图 `shots/permission-guide.png`）。

## 更新检查与自更新

设置页右下「AI 助手与更新」卡片：显示 `版本 v0.1.0 (sha)`、状态行、`检查更新` / `下载 vX` 按钮。

| 环节 | 实现 |
|---|---|
| 版本号 | `Cargo.toml` 的 0.1.0 + `build.rs` 注入 `DLINK_GIT_SHA`（`git rev-parse --short HEAD`，取不到写 `unknown`）；`--version` 同源 |
| 查最新版 | 后台线程 `GET https://api.github.com/repos/1020911401/dlink-desktop/releases/latest`（`ureq` + rustls，10 s 超时）；`404` 视为「还没有 Release」；`update::fetch_latest()` |
| 比较 | `update::is_newer(latest_tag, current)` 逐段数字比较（`v0.2.0 > 0.1.0`，缺段补 0） |
| 下载 | APK 资产的 `browser_download_url` 自动套 `https://gh-proxy.com/` 镜像（车机直连 github.com 常被重置）；Android 用 JNI `Intent ACTION_VIEW + Uri.parse(url)`（`launcher::open_url`）交给系统浏览器/下载器，下载完在通知栏点「安装」；PC 只打印 URL |
| 阻塞模型 | 请求在 `std::thread::spawn` + `mpsc::channel`，`App::poll_update()` 每帧 `try_recv()`；无锁、不卡 UI；检查中也算 animating |

**没做的事（取舍）**：应用内直接调 `PackageInstaller` / `content://` 安装需要 Java `FileProvider`（本 APK 无 Java 代码、只有 `android.app.NativeActivity`），所以新版下载走系统浏览器 + 用户点安装；这是 Android 系统本身也要求的确认步骤。

## 更新（应用内直接更新 + GitHub Release）

- 版本号来自 `Cargo.toml`（当前 **0.1.1**，APK manifest `versionCode=2`）；车机设置页「检查更新」调 GitHub `releases/latest`，比较 tag 与当前版本。
- **一键更新（Android）**：点「下载新版」→ 后台线程用 ureq 下载 APK 到 `/sdcard/Android/data/com.dlink.desktop/files/update.apk`（app 外部私有目录，shell 可读）→ 经 bridge 发 `install <path>` → bridge 以 shell 身份执行 `pm install -r <path>` 并回 `ok` / `err …`（`safe_apk_path` 白名单防注入）。bridge 不在或拿不到目录 → 回退打开浏览器下载（旧行为）。`upd.state` 新增 `Downloading`，`poll_update` 同时轮询 `dl_rx`。
- 发布流程：`cargo build --target aarch64-linux-android --features android` → `python scripts/build_apk.py`（+ `--home`）→ 打 tag `vX.Y.Z` 并 `gh release create vX.Y.Z dist/dlink-desktop.apk ...`（asset 名以 `.apk` 结尾，`parse_release` 取第一个）。
- 注意：**旧版（0.1.0 及以前）没带这个通道**，先在车上更新到 0.1.1 一次（浏览器/脚本推），之后就能应用内直接更新。

## AI 指令助手

点设置页 `AI 助手` 打开弹层（`DLINK_DEMO_AI=1` 启动即开）：一行快捷指令 chips（不用打字）、输入框 + 发送、结果区（模型回复 + 已执行动作 chips）、`配置 API` 里的接口地址 / 模型 / API Key。

| 项 | 说明 |
|---|---|
| 接口 | 任意 OpenAI 兼容 `/chat/completions`：默认 `https://api.deepseek.com/v1` + `deepseek-chat`（`AiConfig`，`ai.rs`）。**OpenCode** 也能直连：`https://opencode.ai/inference/openai/v1`（Zen 按量付费）或 `https://opencode.ai/inference/go/openai/v1`（Go）；Key 用控制台 `oc_sk_…`，模型填 `claude-haiku-5-5` / `gpt-5.1-codex` / `minimax-m3` 等（免费层级模型对 harness 一律 403，须付费或 Go） |
| 配置 | `dlink.conf` 的 `ai_base= / ai_model= / ai_key=`（Android 应用私有目录）；PC 联调用环境变量 `DLINK_AI_KEY / DLINK_AI_BASE / DLINK_AI_MODEL` |
| OpenCode Zen / Go | `ai.rs::opencode_route(base_url)` 命中 `opencode.ai` 时改走 rig 0.47 内置方言：`opencode::new(key)`（Zen）/ `opencode::go_new(key)`（Go，**自动带 `x-opencode-session`**，网关缺这个头会 400 `MissingSessionID`）；方言自带 `/openai/v1/chat/completions` 路径。回归测试 `tests/ai_opencode.rs`：路由识别 + 假服务器抓头（`x-opencode-session`、Bearer、路径） |
| 接入方式（rig） | 走 **rig 0.47** 的经典 Agent：`OpenAIConfig::new(key)` 改 `base_url` → `.client().chat(model)`（显式 Chat Completions wire，绕过 OpenAI 方言默认的 `/responses`）→ `AgentBuilder::new(model).preamble(…).tool(×16).default_max_turns(6).build()`；后台线程里建 `tokio` current-thread runtime `block_on(agent.prompt())`。16 个 `#[derive(JsonSchema)]` 参数的工具（ac_temp / ac_on / fan / auto / recirc / defrost / seat_heat / scene / sunroof / sunshade / trunk / soc_target / soc_forced / page / launch / media）只把 `AiAction` 记进 `Arc<Mutex<Vec>>`，UI 线程再 `apply()` 真正执行 —— 模型调工具、我们执行、结果回传模型，最多 6 轮 |
| 旧路径保留 | `request_openai_http()`（手写 `ureq` + content-JSON + `parse_plan`）留着做对照/降级；`parse_plan`/`apply` 未动，UI 与面板不变 |
| 动作集（→ 现有 `ControlCommand`） | `ac_temp` / `ac_on` / `fan` / `auto` / `recirc` / `defrost` / `seat_heat` / `scene`(一键清凉…洗车) / `sunroof` / `sunshade` / `trunk` / `soc_target` / `soc_forced` / `page` / `launch`(map/music/dial) / `play` / `next` / `prev` |
| 只读数据源 | `app.cmd` 的指令照旧被拦（弹「只读」提示），`apply` 只把真正生效的动作算进「已执行」 |
| 无 key/断网 | 无 key 自动展开配置区并提示；请求失败在结果区显示原因，不卡界面 |

## 视觉修复（2026-12 打磨）

- `Cv::glow_in(r, radius, …)`：按圆角矩形 SDF 二分求交把光晕扇形收进圆角内（回归测试 `tests/theme_glow.rs`）；此前 `clip(art) + glow` 只裁矩形，音乐封面右上角露出一块方形光斑
- 深/浅次要文字与描边对比度上调（深色 `text2 0xDE / text3 0xC4 / card_stroke 0x3C / tile 0x18`；浅色 `text2 0xD6 / text3 0xCC / tile 0x0F`）
- 地图标注：路名改为加粗白字（宣慰大道 / 勐泐大道），「澜沧江」挪到路线光晕之外的河段并按水色提亮，加「雨林公园」绿地地标
- 车辆页车速/挡位从后挡风玻璃色块移到座舱中部；设置页去掉 apk 路径/脚本名等开发术语

## 动效（全部只在「活跃窗口」播放，空闲仍 1Hz）

| 动效 | 实现 |
|---|---|
| 切页滑入 | `set_page` 记方向，0.28s ease-out-cubic 从 ±72 设计单位滑到位；滑入期间用无卡片小底图 + 逐帧画卡片，避免卡片静止/文字滑动错位；宿主烘焙长帧会把 `page_t` 归零，动画不被吞 |
| 按钮悬停/按下 | `theme::anim_bool`（egui `animate_bool_with_time_and_easing`，cubic_out）驱动底色 `mix`、图标 1.07×/0.84× 缩放、Dock Home 半径与光晕、风量风扇按钮、主题分段、数据源切换 |
| 卡片/磁贴 | 快捷场景、常用应用、全部应用磁贴：底色渐变到 `card_hi`、描边淡入、图标徽章放大 1.5–2、应用页右箭头右移 4 |
| 媒体卡 | 「正在播放」旁 4 根跳动均衡器（播放时）、播放键悬停光晕+按压缩放、进度条悬停/拖动加粗 6→8.4、滑块 7→9.5 并带光晕 |
| 导航卡 | 定位点雷达扩散光圈（`t*0.8` 相位），车标沿路线移动 |
| 电量环 | 电量/续航数值缓动（`ease` 3.5/s），充电时环端点呼吸光晕 |
| 数值 | 车速 `disp_speed` 缓动（5/s），状态栏与车辆页同源 |
| Toast | 上滑 16 单位 + 淡入（0.2s 缓出），淡出 0.35s |
| 指针 | 悬停交互区手型光标 |

调试：`DLINK_DEMO_SWIPE=<帧号>` 在第 N 帧自动翻页（截切页动效，见 `shots/transition-slide.png`）；`DLINK_STATS=1` 看 fps/bake 耗时；`DLINK_DEMO_BENCH=1` 启动后在第 16 帧自动跑一轮 10s 帧率实测（结束打一行 `[bench]`）。

**动画帧率上限**：`dlink.conf` 的 `anim_fps=30|60`（或环境变量 `DLINK_ANIM_FPS`，默认 **60**，clamp 到 15–120；空闲一律 1Hz）。设置页「数据源」卡片里有 `帧率 60`（30↔60 切换，落盘 `dlink.conf`）和 `测帧率 10s` 按钮（自动翻页 10 秒 → 打 `[bench]` 日志 + toast 结果）。
`[bench]` 行格式：`target=60fps frames=577 fps=57.8 interval avg/p50/p95/max=…@f<帧号> ms | update avg/max ms | drops(>1.5x budget)=x/n`——`@f<帧号>` 是全场最大帧间隔/最大 update 耗时发生在 bench 内第几帧（翻页约每 0.9s 一次：60fps≈每 54 帧、30fps≈每 27 帧，可据此判断尖峰是不是翻页烘焙）。

## 性能优化（面向 22 款宋 Pro 车机）

| 项 | 做法 | 实测（PC，release 1920×1080） |
|---|---|---|
| 空闲不再 60fps 空转 | 有输入/过渡/toast 时按动画帧率上限重绘（`anim_fps` 默认 **60**，30/60 可切换；空闲 1Hz）；`DLINK_STATS=1` 打点 | 空闲 `1.0 fps │ update 0.45 ms/frame`；60fps `[bench] 57.8 fps │ interval p50 17.0 / p95 19.2 / max 26.0 ms │ update avg 0.46 / max 9.95 ms │ drops 1/577`；30fps `29.0 fps │ p50 34.0 / p95 37.0 / max 43.1 ms │ update max 9.35 ms │ drops 0/289` |
| 帧时钟用真实 dt | `raw_dt` 取 `egui::InputState::time` 差值，不用 `stable_dt`（走 `request_repaint_after` 时 egui 会让 `stable_dt` 回退成 `predicted_dt≈1/60` → 30fps 下 App 时钟 0.5×） | 修复前 30fps 一轮 10s `[bench]` 跑 569 帧/19.9s；修复后 289 帧/9.4s。回归测试 `app_clock_follows_real_dt_at_30fps` |
| 4 页底图预烘焙 | 启动第 2 帧起每帧最多烘 1 页（`prebake` 队列 + `bake_and_cache`，顺带预热 640×360 滑入底图），换主题/尺寸/强调色自动重排 | 翻页帧尖峰消失：`update max` 55 ms → 9–10 ms、`max interval` 196–225 ms → 26–43 ms、`drops` 4–5 → 0–1 |
| 静态底图烘焙 | 渐变 + 光晕 + **本页所有卡片底板/描边/阴影 + Dock** 烘成一张纹理（`theme::bake_scene` / `page_cards`），每帧 1 个 quad；`cv.card()` 遇到已烘焙矩形自动跳过 | 单页烘焙 **32–38 ms**（`bake.bg` 8–9 ms + `bake.full` 24–27 ms）；首帧 `init+first frame 60–70 ms`（原 148 ms）；4 页在启动后 ~0.3s 内预烘完 |
| GL 探针 | 启动打印 `[dlink] GL version=… │ renderer=… │ vendor=… │ sl=…`（`cc.gl`）；egui_glow 按 GLSL 版本自适应 `#version 100`(GLES2) / `#version 300 es`(GLES3)，eframe 自带 OpenGL3.3 → GLES2 → 兼容模式三级上下文回退 | PC：`version=3.3.0 NVIDIA 472.12 … sl=3.30`；车机待测 |
| 烘焙算法 | 背景 1/2 分辨率**按行带并行**；全分辨率用**可分离双线性**（先垂直插值 `lw` 个值、再水平插值，每像素 2 读 1 插值），卡片 SDF 与 `Color32` 输出在同一遍完成（不再分配 24 MB f32 缓冲 + 单独转换 pass）；`DLINK_STATS=1` 打印 `bake.bg` / `bake.full` | 总内存 working set 92.6 MB（峰值 93.0 MB） |
| 单 pass | `max_passes = 1`（全自绘界面不需要二遍布局） | — |
| 细分减量 | 弧段 0.16 rad、图标弧 16 段、`line_smooth` 1 遍、阴影 4 层 | — |
| 车机读信号不再 fork JVM | `dlink-bridge` 拉起**常驻** `app_process` 守护 `dlink.binder.Daemon`（`dist/dlink-binder.jar`，`/system/bin/app_process` + `CLASSPATH`），stdin/stdout 行协议 `tx dev fid` → `<status> <hex>`；守护不可用时自动回落 `service call` | 假守护端到端：200 次读取 13.7 ms（≈0.07 ms/次）；对比每次 `service call` 起一个 JVM（车机上 100–300 ms/次） |

### 手机端安装（人在车边、没有电脑时）

0. **手机端依赖**（一次性）：Termux（官方 GitHub v0.118.3 APK）+ `pkg install -y android-tools termux-api`（android-tools 需要先 `pkg upgrade` 升 libc++，否则 `adb` 报 missing symbol）
1. **只推一次文件**（电脑 + USB 连接手机）：`bash scripts/push_to_phone.sh`（注意 `/sdcard` 是 noexec + Android 16 分区存储：直接 `cp` 会被拒，实际用 base64 走 `run-as com.termux` 写进 `~/dlink`） → 把 `dlink-desktop.apk` / `dlink-desktop-home.apk` / `dlink-bridge` / `dlink-binder.jar` / `dlink-probe` / `phone_install_car.sh` 推到 `/sdcard/Download/dlink/`；手机装了 Termux 且有 root 时自动拷到 `~/dlink`
2. **在车上用手机装**（Termux，`pkg install android-tools` 一次）：
   ```sh
   cd ~/dlink && sh phone_install_car.sh              # 零参数一键：找车机 → 等授权重试 → 推 bridge → install → start → 打 GL 日志
   sh phone_install_car.sh 192.168.43.5               # 指定 IP（扫不到时用）
   sh phone_install_car.sh 192.168.43.5 home          # 指定 IP + HOME 变体设为默认桌面
   # Termux:Widget 桌面一键（把 scripts/termux-shortcuts/*.sh 拷到 ~/.shortcuts/）：点图标 = `sh phone_install_car.sh` / `auto home`
   ```
   - 车机端自动扫描：`dlink-probe --scan <前缀|auto>`（48 线程 TCP 5555；auto = **UDP connect 8.8.8.8 + getsockname 得本机出口 IP → 它的 /24**（libc FFI，不依赖 netlink——Android 16 应用读 `ip addr`/路由表被 SELinux 拒）+ 常见热点/车载网段 `192.168.43/137/42/1/0/10、172.20.10、10.0.0、10.10.0`；支持逗号多前缀）
   - 手机开热点给车机的场景：出口走蜂窝，推不出热点网段 → 手动传车机 IP
   - 坑：`std::net::UdpSocket` 编译出来的 musl 二进制在这台 vivo（Android 16）上启动即 SIGILL，改 libc FFI 的 `socket/connect/getsockname` 后正常
   - `/sdcard` 是 noexec：二进制必须先拷到 Termux 家目录（`~/dlink`）才能执行；`push_to_phone.sh` 有 Termux root 时自动做
   - 首次连接仍需在车机屏幕点「允许 USB 调试」

### 常驻 binder 守护

- 源码 `android-bridge/dlink/binder/Daemon.java`（`ServiceManager` 是 @hide → 反射 `getService("autoservice")`），`python scripts/build_binder_jar.py` 编成 `dist/dlink-binder.jar`
- `dlink-bridge` 参数：`--binder-jar PATH`（默认 `/data/local/tmp/dlink-binder.jar`，存在就用）、`--binder-cmd "CMD"`（PC 上用 `python scripts/fake_binder_daemon.py` 联调）、`--no-daemon` 强制 service call
- TCP 返回行里带 `mode=daemon|service` 便于确认走的哪条路；`deploy_car.sh` 会 push 两个文件并带 `--binder-jar` 启动
- 本机验证：`dlink-bridge --binder-cmd "python scripts/fake_binder_daemon.py" --once` → `soc=78.00 range=85.0 charging=1 proto=CAN mode=daemon`

## 真车部署路径与限制

1. **读数据**：`--source adb` 需要车机开启无线 ADB 且 PC 与车机同网段，或把 `AdbSource` 的
   `Shell.runner` 换成车机内 `service call`（`Shell::local()`）。桌面端 `AdbSource::new(Shell::local(), None)`
   可直接在车机 shell 下工作——前提是进程跑在 shell 身份（`app_process`/adb shell 启动）。
2. **写车控**：`BYDAUTO_*_GET/SET` 是 **signature 级权限**，第三方签名无法获得；可行路线：
   `BydPermissionContext`（ContextWrapper）包装后调 SDK getter（需 `bydauto-openapi.jar` 编译期依赖）、
   或 shell 身份 `service call`/`HelperDaemon`、或 root。本仓库 `ControlCommand` 目前只在 `MockSource` 生效。
3. **Android 打包（已打通，无 Gradle）**：`cargo build -p dlink-desktop --release --target aarch64-linux-android --features android`
   → `python scripts/build_apk.py`（`--home` 出可设默认桌面的 `dist/dlink-desktop-home.apk`）。脚本流程：`aapt2 compile android/res`
   （图标由 `python scripts/make_icon.py` 生成：自适应前景 + 传统各密度 PNG + `#0A84FF` 背景）→ `aapt2 link` → zip 追加
   `lib/arm64-v8a/libdlink_desktop.so`（先 `llvm-strip --strip-unneeded`，**21.0 → 13.5 MB**）→ `zipalign -p 4` → `apksigner`（keystore 口令可用 `DLINK_KS_PASS` 覆盖，默认 `android`）。
   产物 APK ≈ **13.3 MB**（原 20.6 MB）。应用列表点击已走 `Intent` 启动；HOME 变体声明 `HOME/DEFAULT` intent-filter。
4. **麦克风/状态栏等** 在 Android 端可由 egui 窗口层之外的系统层处理，本原型未覆盖。

## 测试

```
cargo test --workspace                        # 67 个测试（fps_bench 10 / ui_logic 24 / ai_update 8 / link 7 / signals 15 …）
cargo test -p dlink-desktop --test ui_logic   # 24 个 headless 交互逻辑测试
cargo test -p dlink-desktop --test fps_bench  # 10 个：prefs 解析/帧率配置/bench 统计/30fps 时钟/预烘焙
```

- 单元：地址表、Parcel 解析（int/float/异常）、模拟行驶耗电、充电升 SOC、空调限幅
- 集成（`tests/adb_source_fake.rs`）：python 脚本充当 fake `adb shell`，端到端验证
  `detect_protocol` → `AdbSource::poll_once` → `VehicleState` 的 CAN 与 CANFD 两条路径，以及 adb 缺失时离线回退
- 集成（`tests/binder_daemon_fake.rs`）：常驻守护协议端到端（ping/读 CAN/CANFD/未知地址拒收/200 次连续读取耗时）
- **交互逻辑（`crates/dlink-desktop/tests/ui_logic.rs`，24 例）**：`egui::Context::run_ui` + 合成 `PointerButton`/`Key` 事件直接驱动 `App::ui_impl`（无需窗口）：
  - Dock：座椅加热 0→1→2→3→0 循环、风量 1→…→7→1 循环、主/副驾温度 ±0.5、Home/车辆/应用/导航跳转
  - 快捷场景：一键清凉/一键温暖/洗车模式的空调状态结果
  - 键盘：C/D/F 开关、空格暂停、1/3 切页、T 主题三态循环、S 截图（`exit_after=false`，不退出程序、进行中不重复发起）
  - 触摸：左右滑动切页（首页→车辆→应用，末页不前进）、媒体进度条点击跳转
  - 只读数据源（离线 bridge）：座椅加热/风量/场景/C 键全部被拦，状态不变并弹「只读」提示
  - 主题：应用页分段按钮切浅色后调色板下一帧变浅；常用应用点击弹「正在打开 …」
- **绘制回归（`tests/layout_bake.rs`、`tests/theme_glow.rs`）**：宽屏烘焙不丢右半卡片；`glow_in` 光晕网格顶点全部落在圆角矩形内（音乐封面方形光斑回归）
- **更新与 AI（`tests/ai_update.rs`，8 例）**：语义化版本比较、Release JSON 解析 + gh-proxy 改写、```json 包裹/未知 action 丢弃/风量夹 0–7、无 key 不发请求、`apply` 把动作落到 mock 车况（温度 24 / 风量 5 / 座椅 2 / 天窗 40 / SOC 50 / 切页 / 暂停）、场景动作等价于空调面板、设置页「AI 助手」按钮 + Esc 关闭
- **rig 工具调用（`tests/ai_rig.rs`，1 例）**：测试内起本机假 `/chat/completions` 服务（第一轮回两个 `tool_calls`：ac_temp 24 / fan 5，第二轮回最终文本），走真实 rig Agent 跑两轮，断言请求带 `tools`、第二轮带 `role:"tool"` 结果、`AiPlan` 的 say 与 actions 正确
- **应用内直连与权限引导（`tests/link.rs`，7 例）**：假 `service` 脚本回 SOC 78 → `probe_with` 成功；权限被拒（stderr SecurityException）→ 失败并指路 dlink-bridge；`direct_connect_with` 成功后切到「车机」只读源；PC 无 `service` 命令时失败但不改源；点设置页「应用内直连」按钮能触发探测；第 6 例点「权限引导」打开弹层、打开时刷新开关状态、Esc 关闭；第 7 例点「设为默认桌面」「取消默认桌面」两按钮（PC 状态为未检测）

## 设计要点

- 设计稿固定 1920×1080，`Cv` 画布按窗口高度等比缩放并居中，任何分辨率都不改布局
- 全部矢量绘制（`theme.rs` 里 40+ 图标、弧形进度环、圆角渐变、径向光晕），不依赖图片资源
- 字体：`C:\Windows\Fonts\msyh.ttc` + `msyhbd.ttc`（可用 `DLINK_FONT` 覆盖；Android 依次找
  NotoSansCJK / MiSans / DroidSansFallback）
- 配色：`Palette::dark()/light()`，`ThemeMode::Auto` 按 18:00–06:00 切深色
- 网络：`ureq`（rustls，无 OpenSSL）+ `serde_json`；Android 交叉编译已验证（aarch64-linux-android），APK 因此从 8.2 MB 涨到 10.7 MB
