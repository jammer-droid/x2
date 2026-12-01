#!/usr/bin/env bash
# x2의 process-compose에 TUI로 붙는다. ssh 터널로 x2의 localhost:8080을 Mac의 PORT로 넘기고, 끝나면 터널을 닫는다.
# 사용: deploy/attach.sh
# 전제: x2의 /etc/x2/pc-token과 같은 값을 담은 ~/.config/x2/pc-token. 처음 한 번 만든다:
#   ssh x2 'sudo install -d -m 700 /etc/x2 && openssl rand -hex 32 | tr -d "\n" | sudo tee /etc/x2/pc-token >/dev/null && sudo chmod 600 /etc/x2/pc-token'
#   mkdir -p ~/.config/x2 && (umask 077 && ssh x2 sudo cat /etc/x2/pc-token >~/.config/x2/pc-token)
set -euo pipefail

HOST=${HOST:-x2}
# 로컬 process-compose가 8080을 쓰므로 다른 포트로 받는다.
PORT=${PORT:-18080}

sock=$(mktemp -u)
ssh -fNM -S "$sock" -o ExitOnForwardFailure=yes -L "$PORT:localhost:8080" "$HOST"
trap 'ssh -S "$sock" -O exit "$HOST" 2>/dev/null' EXIT
process-compose attach -p "$PORT" --token-file ~/.config/x2/pc-token
