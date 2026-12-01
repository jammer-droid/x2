#!/usr/bin/env bash
# 빌드한 hub·gw·node와 process-compose, 그 설정을 x2에 설치하고 x2.service를 재시작한다.
# ~/x2에는 journald 가이드와, 실행 중인 설정을 가리키는 링크를 둔다.
# 사용: deploy/ship.sh [바이너리 디렉터리, 기본 target/linux-aarch64]
# 전제: x2의 /etc/x2/pc-token (deploy/attach.sh 참고)
set -euo pipefail
cd "$(dirname "$0")/.."

HOST=${HOST:-x2}
BIN_DIR=${1:-target/linux-aarch64}
PC_VERSION=v1.124.0
PC_BIN=target/process-compose-$PC_VERSION-linux-arm64

if [[ ! -x $PC_BIN ]]; then
  curl -fsSL "https://github.com/F1bonacc1/process-compose/releases/download/$PC_VERSION/process-compose_linux_arm64.tar.gz" |
    tar -xzf - -O process-compose >"$PC_BIN"
  chmod +x "$PC_BIN"
fi

ssh "$HOST" 'rm -rf /tmp/x2-ship && mkdir /tmp/x2-ship'
scp "$BIN_DIR"/{hub,gw,node} process-compose.yaml deploy/process-compose.server.yaml \
  deploy/systemd/x2.service deploy/JOURNALD.md "$HOST":/tmp/x2-ship/
scp "$PC_BIN" "$HOST":/tmp/x2-ship/process-compose
ssh "$HOST" "sudo install -D -m 755 -t /opt/x2/bin /tmp/x2-ship/{hub,gw,node,process-compose} \
  && sudo install -m 644 -t /opt/x2 /tmp/x2-ship/process-compose{,.server}.yaml \
  && sudo install -m 644 -t /etc/systemd/system /tmp/x2-ship/x2.service \
  && install -D -m 644 -t ~/x2 /tmp/x2-ship/JOURNALD.md \
  && ln -sf /opt/x2/process-compose{,.server}.yaml /etc/systemd/system/x2.service ~/x2/ \
  && sudo systemctl daemon-reload \
  && sudo systemctl enable --quiet x2 \
  && sudo systemctl restart x2 \
  && systemctl is-active x2"
