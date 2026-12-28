#!/data/data/com.termux/files/usr/bin/sh
# 手机上（Termux）一键把 dlink 桌面装到车机（走无线 ADB）。
#
# 用法（在 Termux 里）:
#   sh phone_install_car.sh                 # 自动扫描车机（TCP 5555）并安装
#   sh phone_install_car.sh 192.168.43.5    # 指定车机 IP（默认装普通 APK）
#   sh phone_install_car.sh 192.168.43.5 home   # 装 HOME 变体并设为默认桌面
#   sh phone_install_car.sh 172.16.1.       # 只给「网段前缀」（结尾带点）：扫这个 /24 找车机
#                                           # 手机在 /16 网段（如 172.16.0.95/16）时自动扫描只扫自己那个 /24，用这招
#
# 依赖（Termux 里各装一次）: pkg install android-tools
# 前提: 车机已开机、车机无线 ADB 已开、手机和车机在同一网络（连车机热点，或车机连手机热点/同一 Wi-Fi）
set -u
DIR="$(cd "$(dirname "$0")" && pwd)"
MODE="${2:-apk}"
APK="$DIR/dlink-desktop.apk"
APKH="$DIR/dlink-desktop-home.apk"
BRIDGE="$DIR/dlink-bridge"
JAR="$DIR/dlink-binder.jar"
PROBE="$DIR/dlink-probe"

for f in "$BRIDGE" "$JAR" "$PROBE" "$APK"; do
  [ -f "$f" ] || { echo "缺文件: $f（先在电脑上跑 scripts/push_to_phone.sh 推到手机）"; exit 1; }
done
command -v adb >/dev/null 2>&1 || { echo "缺 adb：在 Termux 里先执行  pkg install android-tools"; exit 1; }
chmod 700 "$PROBE" "$BRIDGE" 2>/dev/null || true

IP="${1:-}"
case "$IP" in
  auto|"")
    echo "== 扫描车机 (TCP 5555)…"
    # Android 10+ 里应用读不到 netlink/路由表：dlink-probe 用 UDP connect 取本机出口 IP 推网段，
    # 再补常见热点/车载网段（见 auto_prefixes）。也可直接传网段前缀：sh phone_install_car.sh 172.16.1.
    IP="$("$PROBE" --scan auto 2>/dev/null | head -1)"
    ;;
  *.)
    echo "== 扫描网段 $IP (TCP 5555)…"
    IP="$("$PROBE" --scan "$IP" 2>/dev/null | head -1)"
    ;;
esac
[ -n "$IP" ] || {
  echo "未扫描到车机。请确认：车机已开机、车机已开无线 ADB、手机和车机在同一网络。"
  echo "  · 手机连的是车机热点或同一 Wi-Fi → 直接重跑本脚本即可（会自动扫本机所在网段）"
  echo "  · 如果是手机开热点给车机：自动扫描扫不到（手机出口走流量），请手动传车机 IP 或网段前缀："
  echo "      sh phone_install_car.sh 192.168.x.x      # 车机 IP"
  echo "      sh phone_install_car.sh 172.16.1.        # 扫 172.16.1.0/24（结尾带点）"
  exit 1
}
case "$IP" in *:*) ADDR="$IP"; IP="${IP%%:*}";; *) ADDR="$IP:5555";; esac
echo "== 车机: $ADDR"

adb connect "$ADDR" >/dev/null 2>&1 || true
STATE="$(adb -s "$ADDR" get-state 2>/dev/null | tr -d '\r' || true)"
if [ "$STATE" != "device" ]; then
  echo "adb 连不上 $ADDR —— 首次连接需在车机屏幕上点「允许 USB 调试」，点完再运行一次本脚本"
  adb connect "$ADDR" 2>&1 | head -2
  exit 1
fi
MODEL="$(adb -s "$ADDR" shell getprop ro.product.model 2>/dev/null | tr -d '\r')"
PROTO="$(adb -s "$ADDR" shell getprop ro.car.protocol 2>/dev/null | tr -d '\r')"
echo "== 型号: $MODEL  协议: $PROTO"

echo "== 推送 bridge / binder jar / probe 到 /data/local/tmp"
adb -s "$ADDR" push "$BRIDGE" /data/local/tmp/dlink-bridge >/dev/null || exit 1
adb -s "$ADDR" push "$JAR" /data/local/tmp/dlink-binder.jar >/dev/null || exit 1
adb -s "$ADDR" push "$PROBE" /data/local/tmp/dlink-probe >/dev/null || exit 1
adb -s "$ADDR" shell "pkill -f dlink-bridge; pkill -f dlink.binder.Daemon; chmod 755 /data/local/tmp/dlink-bridge /data/local/tmp/dlink-probe" >/dev/null 2>&1 || true
adb -s "$ADDR" shell "rm -f /data/local/tmp/dlink-bridge.ready; nohup /data/local/tmp/dlink-bridge --binder-jar /data/local/tmp/dlink-binder.jar --ready-file /data/local/tmp/dlink-bridge.ready >/dev/null 2>&1 &" >/dev/null 2>&1 || true
sleep 4
READY="$(adb -s "$ADDR" shell 'cat /data/local/tmp/dlink-bridge.ready 2>/dev/null' | tr -d '\r')"
echo "== bridge 就绪行: ${READY:-（空：看 logcat 或稍后重试）}"

if [ "$MODE" = "home" ]; then
  [ -f "$APKH" ] || { echo "缺 $APKH（电脑上 python scripts/build_apk.py --home 生成后重新 push）"; exit 1; }
  echo "== 安装 HOME 变体并设为默认桌面"
  adb -s "$ADDR" install -r "$APKH" || exit 1
  adb -s "$ADDR" shell "cmd package set-home-activity com.dlink.desktop/android.app.NativeActivity" >/dev/null 2>&1 || true
else
  echo "== 安装 APK"
  adb -s "$ADDR" install -r "$APK" || exit 1
fi

adb -s "$ADDR" shell "am start -n com.dlink.desktop/android.app.NativeActivity" >/dev/null 2>&1 || true
sleep 2
echo "== 已启动，最近日志:"
adb -s "$ADDR" logcat -d -t 300 2>/dev/null | grep -E "\[dlink\]|\[stats\]|\[bench\]|AndroidRuntime" | tail -8 || true
echo "完成。"
