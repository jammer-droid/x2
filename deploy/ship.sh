#!/usr/bin/env bash
# deploy/hosts/<호스트>마다 빌드한 hub·gw·node와 process-compose, 그 호스트의 process-compose.yaml과 프로세스 설정(*.toml), 맵 파일(config/map.bin), spawn 목록 파일(config/spawns.bin), Alloy 설정을 설치하고 x2.service와 alloy.service를 재시작한다.
# 디렉터리 이름이 Tailscale 이름이고, 바이너리는 호스트의 `uname -m`으로 target/linux-<arch>에서 고른다.
# 이름 순서로 돌아 hub가 있는 x2가 먼저 재시작된다. gw는 끊긴 hub에 다시 붙지 않으므로 다른 호스트의 gw는 그 뒤에 재시작돼야 한다.
# ~/x2에는 journald 가이드와, 실행 중인 설정을 가리키는 링크를 둔다.
# 사용: DOMAIN=<호스트 이름 뒤에 붙일 tailnet 도메인, 기본 없음> deploy/ship.sh
# 전제: 각 호스트의 /etc/x2/pc-token (deploy/attach.sh 참고), /etc/x2/grafana-cloud-token (Grafana Cloud access policy 토큰), /etc/x2/grafana-cloud.env (GRAFANA_LOKI_URL·GRAFANA_LOKI_USER·GRAFANA_PROM_URL·GRAFANA_PROM_USER),
#   Alloy. Alloy는 처음 한 번 설치한다(https://grafana.com/docs/alloy/latest/set-up/install/linux/):
#   apt.grafana.com 저장소를 더하고 sudo apt-get install alloy
#   sudo usermod -aG adm,systemd-journal alloy   # 이 그룹이 없으면 journald를 오류 없이 못 읽는다
set -euo pipefail
cd "$(dirname "$0")/.."

PC_VERSION=v1.124.0

for dir in deploy/hosts/*; do
  host=$(basename "$dir")${DOMAIN:-}
  arch=$(ssh "$host" uname -m)
  pc_arch=${arch/x86_64/amd64}
  pc_arch=${pc_arch/aarch64/arm64}
  pc_bin=target/process-compose-$PC_VERSION-linux-$pc_arch

  if [[ ! -x $pc_bin ]]; then
    curl -fsSL "https://github.com/F1bonacc1/process-compose/releases/download/$PC_VERSION/process-compose_linux_$pc_arch.tar.gz" |
      tar -xzf - -O process-compose >"$pc_bin"
    chmod +x "$pc_bin"
  fi

  ssh "$host" 'rm -rf /tmp/x2-ship && mkdir /tmp/x2-ship'
  scp target/linux-"$arch"/{hub,gw,node} config/map.bin config/spawns.bin deploy/systemd/x2.service deploy/JOURNALD.md deploy/alloy/config.alloy \
    deploy/systemd/alloy.service.d/token.conf "$host":/tmp/x2-ship/
  scp "$pc_bin" "$host":/tmp/x2-ship/process-compose
  scp -r "$dir" "$host":/tmp/x2-ship/host
  ssh "$host" "sudo install -D -m 755 -t /opt/x2/bin /tmp/x2-ship/{hub,gw,node,process-compose} \
    && sudo install -m 644 -t /opt/x2 /tmp/x2-ship/host/process-compose.yaml \
    && sudo rm -rf /opt/x2/config \
    && sudo install -D -m 644 -t /opt/x2/config /tmp/x2-ship/host/*.toml /tmp/x2-ship/map.bin /tmp/x2-ship/spawns.bin \
    && sudo install -m 644 -t /etc/systemd/system /tmp/x2-ship/x2.service \
    && sudo install -m 644 -t /etc/alloy /tmp/x2-ship/config.alloy \
    && sudo install -D -m 644 -t /etc/systemd/system/alloy.service.d /tmp/x2-ship/token.conf \
    && install -D -m 644 -t ~/x2 /tmp/x2-ship/JOURNALD.md \
    && ln -sf /opt/x2/process-compose.yaml /etc/systemd/system/x2.service ~/x2/ \
    && sudo systemctl daemon-reload \
    && sudo systemctl enable --quiet x2 alloy \
    && sudo systemctl restart x2 alloy \
    && systemctl is-active x2 alloy"
done
