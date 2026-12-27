#!/usr/bin/env bash
# 车机自动侦测 + 首次发现即自动部署（给 Hermes cron 用，no_agent 模式：有 stdout 才推送，无输出静默）。
#   - 每 5 分钟跑一次（hermes cronjob `car-watch`）
#   - 发现车机且 IP 未部署过 → probe + bridge + APK 安装启动 → 打印一行状态
#   - 找不到 / 已部署过同 IP → 静默退出
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ROOT_W="$(cygpath -m "$ROOT" 2>/dev/null || echo "$ROOT")"
LOG="$ROOT/dist/car_watch.log"
STATE="$ROOT/dist/car_watch.state"
mkdir -p "$ROOT/dist"
ts() { date "+%Y-%m-%d %H:%M:%S"; }

IP="$(python "$ROOT_W/scripts/discover_car.py" --quiet 2>>"$LOG" | tail -1)"
echo "$(ts) discover -> ${IP:-none}" >> "$LOG"
if [ -z "$IP" ]; then
  exit 0
fi

PREV="$(cat "$STATE" 2>/dev/null || true)"
if [ "$PREV" = "$IP|0" ]; then
  exit 0   # 同 IP 已部署过：静默，避免每 5 分钟重装 APK
fi

if bash "$ROOT/scripts/deploy_car.sh" "$IP" all >>"$LOG" 2>&1; then
  echo "$IP|0" > "$STATE"
  echo "车机已自动连接 $IP：probe / bridge / APK 已部署并启动（$(ts)）"
else
  echo "$IP|1" > "$STATE"
  echo "车机 $IP 已发现，但部署失败（详见 dist/car_watch.log 末尾）"
fi
exit 0
