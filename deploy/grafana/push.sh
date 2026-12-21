#!/usr/bin/env bash
# deploy/grafana/*.json 대시보드를 Grafana($GRAFANA)에 올린다. 같은 uid가 있으면 덮어쓴다.
# 화면에서 고쳤다면 Settings → JSON Model을 이 디렉터리에 다시 저장하고 커밋한다.
# 사용: GRAFANA=https://<stack>.grafana.net deploy/grafana/push.sh
# 전제: ~/.config/x2/grafana-sa-token (Grafana 서비스 계정 x2-agent의 토큰, Editor)
set -euo pipefail
cd "$(dirname "$0")"

GRAFANA=${GRAFANA:?set GRAFANA=https://<stack>.grafana.net}
TOKEN_FILE=~/.config/x2/grafana-sa-token

for f in *.json; do
  # 토큰을 명령줄 인자로 넘기지 않도록 헤더를 파일 디스크립터로 준다.
  jq '{dashboard: ., overwrite: true}' "$f" |
    curl -fsS -H @<(printf 'Authorization: Bearer %s' "$(<"$TOKEN_FILE")") \
      -H 'Content-Type: application/json' --data-binary @- "$GRAFANA/api/dashboards/db"
  echo
done
