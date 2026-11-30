#!/usr/bin/env bash
# 빌드한 hub·gw·node와 systemd 유닛을 x2에 설치하고 재시작한다.
# 사용: deploy/ship.sh [바이너리 디렉터리, 기본 target/linux-aarch64]
set -euo pipefail
cd "$(dirname "$0")/.."

HOST=${HOST:-x2}
BIN_DIR=${1:-target/linux-aarch64}
# world가 x=500에서 둘로 나뉘어 node가 둘 필요하다. hub는 붙은 순서로 node 번호를 준다.
UNITS="x2-hub x2-gw x2-node@a x2-node@b"

ssh "$HOST" 'rm -rf /tmp/x2-ship && mkdir /tmp/x2-ship'
scp "$BIN_DIR"/{hub,gw,node} deploy/systemd/*.service "$HOST":/tmp/x2-ship/
ssh "$HOST" "sudo install -D -m 755 -t /opt/x2/bin /tmp/x2-ship/{hub,gw,node} \
  && sudo install -m 644 -t /etc/systemd/system /tmp/x2-ship/*.service \
  && sudo systemctl daemon-reload \
  && sudo systemctl enable --quiet $UNITS \
  && sudo systemctl restart $UNITS \
  && systemctl is-active $UNITS"
