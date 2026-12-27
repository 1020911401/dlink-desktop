#!/usr/bin/env bash
# 把桌面推到车机上并运行（车机侧三件套：dlink-bridge / dlink-probe / dlink-desktop.apk）。
# 用法：
#   scripts/deploy_car.sh <车机IP[:5555]|auto> [probe|bridge|apk|home|check|launch|all]
#     auto   不填 IP：mDNS + 扫本机网段/常见热点网段找 5555 端口并 adb 确认
#     launch 冷启动计时：force-stop → am start -W（TotalTime/WaitTime）→ 抓 [dlink] 日志（init/first frame/wake）
#     apk    普通安装并启动（原厂桌面仍是 HOME，按 Home 键回原厂桌面）
#     home   安装 dist/dlink-desktop-home.apk 并设为本车默认桌面（cmd package set-home-activity）
#     check  只查看：当前 HOME/前台 Activity、原厂桌面进程是否存活、当前占 CPU 的进程
# 前提：车机已开无线 ADB，且本机与车机同网段（首次连接需在车机上点「允许调试」）。
set -u
ADB="${ADB:-/c/Users/z/projects/phone-agent/tools/platform-tools/adb.exe}"
TARGET="${1:-}"
WHAT="${2:-all}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ROOTW="$(cygpath -m "$ROOT" 2>/dev/null || echo "$ROOT")"   # Windows adb.exe 需要 C:/... 形式

if [ -z "$TARGET" ] || [ "$TARGET" = "auto" ]; then
  # 不填 IP（或写 auto）：mDNS + 扫网段自动侦测
  TARGET="$(python "$ROOT/scripts/discover_car.py" --quiet | tail -1)"
  if [ -z "$TARGET" ]; then
    echo "自动侦测未找到车机（车机需开机、连到同一网络、已开无线 ADB）"; exit 1
  fi
  echo "== 自动侦测到车机: $TARGET"
fi
case "$TARGET" in *:*) ;; *) TARGET="$TARGET:5555" ;; esac

echo "== adb connect $TARGET"
"$ADB" connect "$TARGET" || exit 1
sleep 1
"$ADB" devices -l
A=("$ADB" -s "$TARGET")

if [ "$WHAT" = "probe" ] || [ "$WHAT" = "all" ]; then
  PROBE="$ROOT/target/aarch64-unknown-linux-musl/release/dlink-probe"
  [ -f "$PROBE" ] || { echo "缺 $PROBE"; exit 1; }
  echo "== push dlink-probe (aarch64 static) -> /data/local/tmp"
  "${A[@]}" push "$ROOTW/target/aarch64-unknown-linux-musl/release/dlink-probe" /data/local/tmp/dlink-probe || exit 1
  "${A[@]}" shell "chmod 755 /data/local/tmp/dlink-probe"
  echo "== run probe on head unit (shell uid)"
  "${A[@]}" shell "/data/local/tmp/dlink-probe --all" || true
fi

if [ "$WHAT" = "bridge" ] || [ "$WHAT" = "all" ]; then
  BRIDGE="$ROOT/target/aarch64-unknown-linux-musl/release/dlink-bridge"
  JAR="$ROOT/dist/dlink-binder.jar"
  [ -f "$BRIDGE" ] || { echo "缺 $BRIDGE"; exit 1; }
  [ -f "$JAR" ] || { echo "缺 $JAR（python scripts/build_binder_jar.py）"; exit 1; }
  echo "== push dlink-bridge + dlink-binder.jar (常驻 app_process 守护) -> /data/local/tmp"
  "${A[@]}" push "$ROOTW/target/aarch64-unknown-linux-musl/release/dlink-bridge" /data/local/tmp/dlink-bridge || exit 1
  "${A[@]}" push "$ROOTW/dist/dlink-binder.jar" /data/local/tmp/dlink-binder.jar || exit 1
  "${A[@]}" shell "pkill -f dlink-bridge; pkill -f dlink.binder.Daemon; chmod 755 /data/local/tmp/dlink-bridge"
  "${A[@]}" shell "rm -f /data/local/tmp/dlink-bridge.ready; nohup /data/local/tmp/dlink-bridge --binder-jar /data/local/tmp/dlink-binder.jar --ready-file /data/local/tmp/dlink-bridge.ready >/dev/null 2>&1 &"
  sleep 4
  echo "== bridge ready line:"
  "${A[@]}" shell "cat /data/local/tmp/dlink-bridge.ready 2>/dev/null || echo '(no ready file yet)'"
  echo "== bridge self check:"
  "${A[@]}" shell "(echo state | nc 127.0.0.1 45678) 2>/dev/null || echo '(no nc on device — 看上面 ready 行即可)'"
fi

if [ "$WHAT" = "launch" ]; then
  echo "== 冷启动：force-stop → am start -W"
  "${A[@]}" shell "am force-stop com.dlink.desktop"
  sleep 1
  "${A[@]}" shell "am start -W -n com.dlink.desktop/android.app.NativeActivity" | grep -E "Status|Activity|TotalTime|WaitTime|Error" || true
  sleep 3
  echo "== [dlink] 日志（init / first frame / wake）"
  "${A[@]}" logcat -d -t 200 | grep -E "\[dlink\]|\[stats\]" | tail -15 || true
  echo "== 回 Home 再回来（唤醒路径）：按 HOME → 重新拉起 → 看是否打印 wake 或重新 init"
  "${A[@]}" shell "input keyevent KEYCODE_HOME"; sleep 2
  "${A[@]}" shell "am start -n com.dlink.desktop/android.app.NativeActivity"; sleep 2
  "${A[@]}" logcat -d -t 80 | grep -E "\[dlink\]" | tail -8 || true
fi

if [ "$WHAT" = "check" ]; then
  echo "== 当前 HOME（默认桌面）"
  "${A[@]}" shell "cmd package resolve-activity -c android.intent.category.HOME -a android.intent.action.MAIN | grep -E 'packageName|name=' || true"
  echo "== 前台 Activity / 焦点窗口"
  "${A[@]}" shell "dumpsys activity activities | grep -E 'ResumedActivity|mFocusedApp' | head -5; dumpsys window | grep -E 'mCurrentFocus|mFocusedApp' | head -5"
  echo "== 桌面/系统 UI 相关进程（原厂桌面是否还在跑）"
  "${A[@]}" shell "ps -A -o PID,S,RSS,NAME | grep -i -E 'launcher|home|byd|systemui|dlink' | head -20"
  echo "== CPU 占用前 12"
  "${A[@]}" shell "top -b -n 1 -m 12 -o PID,%CPU,RES,ARGS 2>/dev/null | head -20 || dumpsys cpuinfo | head -30"
fi

if [ "$WHAT" = "home" ]; then
  APKH="$ROOT/dist/dlink-desktop-home.apk"
  [ -f "$APKH" ] || { echo "缺 $APKH（python scripts/build_apk.py --home）"; exit 1; }
  echo "== install HOME 变体并设为默认桌面"
  "${A[@]}" install -r "$ROOTW/dist/dlink-desktop-home.apk" || exit 1
  "${A[@]}" shell "cmd package set-home-activity com.dlink.desktop/android.app.NativeActivity" || true
  "${A[@]}" shell "am start -n com.dlink.desktop/android.app.NativeActivity" || true
  sleep 2
  "${A[@]}" shell "cmd package resolve-activity -c android.intent.category.HOME -a android.intent.action.MAIN | grep -E 'packageName|name=' || true"
fi

if [ "$WHAT" = "apk" ] || [ "$WHAT" = "all" ]; then
  APK="$ROOT/dist/dlink-desktop.apk"
  [ -f "$APK" ] || { echo "缺 $APK（python scripts/build_apk.py）"; exit 1; }
  echo "== install APK"
  "${A[@]}" install -r "$ROOTW/dist/dlink-desktop.apk" || exit 1
  echo "== launch NativeActivity"
  "${A[@]}" shell "am start -n com.dlink.desktop/android.app.NativeActivity" || true
  sleep 3
  echo "== logcat (dlink / RustStdoutStderr / AndroidRuntime)"
  "${A[@]}" logcat -d -t 120 | grep -i -E "dlink|RustStdout|AndroidRuntime|NativeActivity" | tail -30 || true
fi

echo "== 截图: \"$ADB\" -s $TARGET exec-out screencap -p > shot.png"
