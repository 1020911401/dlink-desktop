#!/data/data/com.termux/files/usr/bin/sh
# 手机（Termux）一键把 DiLink 桌面装到车机 —— 走无线 ADB。
#
# 用法（Termux 里，在 ~/dlink 目录）:
#   sh phone_install_car.sh                    # 自动找车机 → 连接 → 装（最常用）
#   sh phone_install_car.sh 192.168.43.5       # 指定车机 IP
#   sh phone_install_car.sh 192.168.43.5 home  # 装 HOME 变体并设为默认桌面
#   sh phone_install_car.sh auto home          # 自动找 + 设默认桌面
#
# 依赖: pkg install -y android-tools（Termux 里装一次）
# 前提: 车机开机 + 车机开着「USB 调试」（开发者选项里）、手机和车机在同一网络
set -u

DIR="$(cd "$(dirname "$0")" && pwd)"
ARG1="${1:-}"
MODE="${2:-apk}"
APK="$DIR/dlink-desktop.apk"
APKH="$DIR/dlink-desktop-home.apk"
BRIDGE="$DIR/dlink-bridge"
JAR="$DIR/dlink-binder.jar"
PROBE="$DIR/dlink-probe"

say()  { printf '\n\033[1;36m== %s\033[0m\n' "$*"; }
warn() { printf '\033[1;33m!! %s\033[0m\n' "$*"; }
die()  { printf '\033[1;31mxx %s\033[0m\n' "$*"; exit 1; }

# ---------- 0. 检查 ----------
command -v adb >/dev/null 2>&1 || die "缺 adb：先在 Termux 里执行  pkg install -y android-tools"
for f in "$BRIDGE" "$JAR" "$PROBE" "$APK"; do
  [ -f "$f" ] || die "缺文件 $f（在电脑上跑 scripts/push_to_phone.sh 重新推）"
done
chmod 700 "$PROBE" "$BRIDGE" 2>/dev/null || true

# ---------- 1. 找车机 IP ----------
IP="$ARG1"
case "$IP" in
  ""|auto)
    say "第 1 步：找车机（扫 5555 端口，约 10–20 秒）"
    IP="$("$PROBE" --scan auto 2>/dev/null | head -1)"
    ;;
  *.)
    say "第 1 步：扫网段 $IP 找车机（约 10–20 秒）"
    IP="$("$PROBE" --scan "$IP" 2>/dev/null | head -1)"
    ;;
esac

if [ -z "$IP" ]; then
  warn "没扫到车机。常见原因：① 车机没开 USB 调试 ② 手机和车机不在同一网络"
  if [ -t 0 ]; then
    printf '请直接输入车机 IP（车机 设置→WLAN/热点 里能看到；直接回车退出）: '
    read -r IP
  fi
fi
[ -n "$IP" ] || die "没有车机 IP。用法：sh phone_install_car.sh 192.168.x.x "

case "$IP" in
  *:*) ADDR="$IP"; IP="${IP%%:*}";;
  *)   ADDR="$IP:5555";;
esac
say "车机地址: $ADDR"

# ---------- 2. 连接（等车机屏幕上点「允许 USB 调试」） ----------
adb connect "$ADDR" >/dev/null 2>&1 || true
STATE="$(adb -s "$ADDR" get-state 2>/dev/null | tr -d '\r')"
TRIES=0
while [ "$STATE" != "device" ] && [ "$TRIES" -lt 45 ]; do
  case "$TRIES" in
    0|10|25)
      warn "请现在到车机屏幕上点「允许 USB 调试」（勾上「一律允许」再点允许）"
      adb connect "$ADDR" >/dev/null 2>&1 || true
      ;;
  esac
  sleep 2
  TRIES=$((TRIES + 1))
  STATE="$(adb -s "$ADDR" get-state 2>/dev/null | tr -d '\r')"
  [ "$STATE" = "device" ] && break
  printf '.'
done
printf '\n'
[ "$STATE" = "device" ] || die "连不上 $ADDR（检查：车机 USB 调试开了没 / IP 对不对 / 是否同一网络；重试可再加 IP 指定）"
say "已连上车机"

# ---------- 3. 推 bridge / jar / probe 并启动常驻 bridge ----------
say "第 2 步：推 bridge（读车况用）并启动"
adb -s "$ADDR" push "$BRIDGE" /data/local/tmp/dlink-bridge >/dev/null || die "push dlink-bridge 失败"
adb -s "$ADDR" push "$JAR" /data/local/tmp/dlink-binder.jar >/dev/null || die "push dlink-binder.jar 失败"
adb -s "$ADDR" push "$PROBE" /data/local/tmp/dlink-probe >/dev/null || die "push dlink-probe 失败"
adb -s "$ADDR" shell "pkill -f dlink-bridge; pkill -f dlink.binder.Daemon; chmod 755 /data/local/tmp/dlink-bridge /data/local/tmp/dlink-probe" >/dev/null 2>&1 || true
adb -s "$ADDR" shell "rm -f /data/local/tmp/dlink-bridge.ready; nohup /data/local/tmp/dlink-bridge --binder-jar /data/local/tmp/dlink-binder.jar --ready-file /data/local/tmp/dlink-bridge.ready >/dev/null 2>&1 &" >/dev/null 2>&1 || true
sleep 4
READY="$(adb -s "$ADDR" shell 'cat /data/local/tmp/dlink-bridge.ready 2>/dev/null' | tr -d '\r')"
if [ -n "$READY" ]; then
  echo "   bridge 就绪: $READY"
else
  warn "bridge 还没就绪（不影响装 APK；稍后重跑本脚本或进应用点「车机信号」桥会自动重连）"
fi

# ---------- 4. 安装 APK ----------
if [ "$MODE" = "home" ]; then
  [ -f "$APKH" ] || die "缺 $APKH（在电脑上 python scripts/build_apk.py --home 重新生成后推过来）"
  say "第 3 步：安装 HOME 变体（可设为默认桌面）"
  adb -s "$ADDR" install -r "$APKH" || die "APK 安装失败"
  adb -s "$ADDR" shell "cmd package set-home-activity com.dlink.desktop/android.app.NativeActivity" >/dev/null 2>&1 || true
else
  say "第 3 步：安装 APK"
  adb -s "$ADDR" install -r "$APK" || die "APK 安装失败"
fi

# ---------- 5. 启动 + 打印关键日志 ----------
say "第 4 步：启动「DiLink桌面」"
adb -s "$ADDR" shell "am start -n com.dlink.desktop/android.app.NativeActivity" >/dev/null 2>&1 || true
sleep 2
GL=""
for i in 1 2 3 4 5 6; do
  GL="$(adb -s "$ADDR" logcat -d -t 400 2>/dev/null | grep -m1 "\[dlink\] GL")"
  [ -n "$GL" ] && break
  sleep 1
done
if [ -n "$GL" ]; then
  echo "   $GL"
else
  warn "没抓到 [dlink] GL 日志（应用可能还在启动；可稍后执行： adb -s $ADDR logcat -d | grep \"\[dlink\]\"）"
fi
adb -s "$ADDR" logcat -d -t 300 2>/dev/null | grep -E "\[dlink\] init|\[bench\]|AndroidRuntime" | tail -4 || true

cat <<EOF

================ 完成 ================
车机上已装好「DiLink桌面」。接下来在车机上：
 1) 打开「DiLink桌面」→ 设置 → 数据源 → 点「测帧率 10s」看 [bench] 结果（想看日志可跑下条）
 2) 数据源点「车机信号」连车况（bridge 已启动）
 3) 设置 → AI 助手 → 配置 API：base 填 https://opencode.ai/inference/go/openai/v1
                              模型 minimax-m3，Key 填 oc_sk_…（控制台新建）
看日志：  adb -s $ADDR logcat | grep -E "\\[dlink\\]|\\[bench\\]"
EOF
