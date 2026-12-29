#!/usr/bin/env bash
# 在电脑上把「车机安装包 + 手机端安装脚本」推到已连接的安卓手机（USB 调试）。
# 用法: scripts/push_to_phone.sh [设备序列号]
#   推完在手机 Termux 里：  cd ~/dlink && sh phone_install_car.sh
set -u
ADB="${ADB:-/c/Users/z/projects/phone-agent/tools/platform-tools/adb.exe}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SERIAL="${1:-}"
if [ -z "$SERIAL" ]; then
  SERIAL="$("$ADB" devices | awk 'NR>1 && $2=="device"{print $1; exit}')"
fi
if [ -z "$SERIAL" ]; then
  echo "没有已连接的手机（USB 调试打开、授权后重试）"; exit 1
fi
A=("$ADB" -s "$SERIAL")
ROOTW="$(cygpath -m "$ROOT" 2>/dev/null || echo "$ROOT")"   # Windows adb 需要 C:/... 形式
echo "== 手机: $SERIAL"
"${A[@]}" shell "mkdir -p /sdcard/Download/dlink" >/dev/null 2>&1 || { echo "adb shell 失败"; exit 1; }

FILES=(
  "dist/dlink-desktop.apk"
  "dist/dlink-desktop-home.apk"
  "dist/dlink-binder.jar"
  "target/aarch64-unknown-linux-musl/release/dlink-bridge"
  "target/aarch64-unknown-linux-musl/release/dlink-probe"
  "scripts/phone_install_car.sh"
)
for f in "${FILES[@]}"; do
  if [ ! -f "$ROOT/$f" ]; then
    echo "缺 $ROOT/$f（先构建：cargo build -p dlink-probe -p dlink-bridge --release --target aarch64-unknown-linux-musl；python scripts/build_apk.py；python scripts/build_binder_jar.py）"
    exit 1
  fi
  "${A[@]}" push "$ROOTW/$f" "/sdcard/Download/dlink/$(basename "$f")" >/dev/null || { echo "push 失败: $f"; exit 1; }
done
echo "== 已推到 /sdcard/Download/dlink/（$(echo "${FILES[@]}" | wc -w) 个文件）"

# 不需要 root：Termux 是 debuggable（F-Droid 版）时，用 run-as 把文件 base64 写进 ~/dlink（/sdcard 是 noexec）
if "${A[@]}" shell "run-as com.termux true" >/dev/null 2>&1; then
  for f in "${FILES[@]}"; do
    b="$(basename "$f")"
    base64 -w0 "$ROOT/$f" | "${A[@]}" shell "run-as com.termux sh -c 'base64 -d > files/home/dlink/$b'" || echo "run-as 写入失败: $b"
  done
  "${A[@]}" shell "run-as com.termux sh -c 'cd files/home/dlink && chmod 700 dlink-bridge dlink-probe'" >/dev/null 2>&1
  echo "== 已用 run-as 写入 Termux 家目录 ~/dlink（无需 root，可直接 sh phone_install_car.sh）"
fi

# Termux 家目录不是 /sdcard（/sdcard 挂载 noexec 不能直接跑二进制）：
# 有 Termux 且手机已 root 时，自动拷到 ~/dlink 并 chmod
if "${A[@]}" shell "pm list packages 2>/dev/null | grep -q com.termux"; then
  if "${A[@]}" shell "su -c 'mkdir -p /data/data/com.termux/files/home/dlink && cp /sdcard/Download/dlink/* /data/data/com.termux/files/home/dlink/ && chmod 755 /data/data/com.termux/files/home/dlink/dlink-probe /data/data/com.termux/files/home/dlink/dlink-bridge && chown -R \$(stat -c %u:%g /data/data/com.termux/files/home) /data/data/com.termux/files/home/dlink'" >/dev/null 2>&1; then
    echo "== 已拷入 Termux 家目录 ~/dlink（可直接运行）"
  else
    echo "== 检测到 Termux 但没有 root 自动拷贝：在 Termux 里手动执行"
    echo "   mkdir -p ~/dlink && cp ~/storage/downloads/dlink/* ~/dlink/ && chmod 755 ~/dlink/dlink-probe ~/dlink/dlink-bridge"
  fi
else
  echo "== 手机上没有 Termux；任选其一："
  echo "   A) 装 Termux（F-Droid/官网）→ pkg install android-tools → 按下面步骤"
  echo "   B) 装「MT 管理器」等带 root 终端的文件管理器，把 /sdcard/Download/dlink 复制到 /data/local/tmp/dlink 后 su 执行 sh phone_install_car.sh"
fi

cat <<'EOF'

在手机 Termux 里使用：
  cd ~/dlink
  sh phone_install_car.sh                 # 自动扫描车机（同网段 TCP 5555）并安装
  sh phone_install_car.sh 192.168.43.5    # 指定车机 IP
  sh phone_install_car.sh 192.168.43.5 home   # 装 HOME 变体并设为默认桌面
首次连接车机时，车机屏幕会弹「允许 USB 调试」，点允许后再跑一次。
EOF
