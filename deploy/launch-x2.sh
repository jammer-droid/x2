#!/usr/bin/env bash
# x2 VM(A1 Flex)을 private-subnet에 만든다. 재고가 없으면 INTERVAL초마다 다시 시도한다.
# 첫 부팅 때 cloud-init이 Tailscale을 설치하고 auth key로 tailnet에 등록한다.
#
# 사용: TS_AUTHKEY='<발급한 auth key 전체, tskey-auth-로 시작>' caffeinate -i deploy/launch-x2.sh
# 전제: ~/.oci/config(API key), main-vcn의 private-subnet, ~/.ssh/id_ed25519.pub
set -euo pipefail

: "${TS_AUTHKEY:?Tailscale auth key를 TS_AUTHKEY에 넣는다}"
NAME=x2
SHAPE=VM.Standard.A1.Flex
OCPUS=${OCPUS:-2}
MEMORY_GB=${MEMORY_GB:-12}
INTERVAL=${INTERVAL:-120}

log() { echo "$(date '+%F %T') $*"; }

tenancy=$(awk -F' *= *' '$1 == "tenancy" { print $2; exit }' ~/.oci/config)
ad=$(oci iam availability-domain list --compartment-id "$tenancy" --query 'data[0].name' --raw-output)
subnet=$(oci network subnet list --compartment-id "$tenancy" --display-name private-subnet \
  --query 'data[0].id' --raw-output)
image=$(oci compute image list --compartment-id "$tenancy" --operating-system 'Canonical Ubuntu' \
  --operating-system-version 24.04 --shape "$SHAPE" --sort-by TIMECREATED --sort-order DESC \
  --query 'data[0].id' --raw-output)
log "ad=$ad subnet=$subnet image=$image shape=$SHAPE ${OCPUS}/${MEMORY_GB}"

# 같은 이름이 이미 떠 있으면 두 번 만들지 않는다.
existing=$(oci compute instance list --compartment-id "$tenancy" --display-name "$NAME" \
  --query 'data[?"lifecycle-state"!=`TERMINATED`].id | [0]' --raw-output 2>/dev/null || true)
if [[ $existing == ocid1.instance.* ]]; then
  log "$NAME 이미 있음: $existing"
  exit 0
fi

userdata=$(mktemp)
trap 'rm -f "$userdata"' EXIT
cat >"$userdata" <<EOF
#!/bin/bash
curl -fsSL https://tailscale.com/install.sh | sh
tailscale up --auth-key=$TS_AUTHKEY --hostname=$NAME
EOF

while true; do
  if out=$(oci compute instance launch \
    --compartment-id "$tenancy" --availability-domain "$ad" \
    --display-name "$NAME" --hostname-label "$NAME" \
    --shape "$SHAPE" --shape-config "{\"ocpus\": $OCPUS, \"memoryInGBs\": $MEMORY_GB}" \
    --image-id "$image" --subnet-id "$subnet" --assign-public-ip false \
    --ssh-authorized-keys-file ~/.ssh/id_ed25519.pub --user-data-file "$userdata" \
    --query 'data.id' --raw-output 2>&1); then
    log "생성: $out"
    osascript -e "display notification \"$NAME 생성됨\" with title \"OCI\"" || true
    exit 0
  fi
  case $out in
    *capacity* | *TooManyRequests*) log "재고 없음, ${INTERVAL}초 뒤 다시 시도" ;;
    *) echo "$out" >&2; exit 1 ;;
  esac
  sleep "$INTERVAL"
done
