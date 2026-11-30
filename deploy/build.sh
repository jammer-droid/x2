#!/usr/bin/env bash
# hub·gw·node를 x2용 aarch64 Linux 바이너리로 빌드한다. 결과: target/linux-aarch64/{hub,gw,node}
# Debian bookworm(glibc 2.36) 컨테이너에서 빌드해서 x2(Ubuntu 24.04, glibc 2.39)에서 돌아간다.
# 소스는 tar로 넣고 바이너리는 tar로 꺼낸다. docker VM에 repo가 마운트되어 있지 않아도 된다.
# 의존성과 빌드 캐시는 docker volume(x2-cargo, x2-target)에 남겨 다음 빌드를 빠르게 한다.
set -euo pipefail
cd "$(dirname "$0")/.."

OUT=target/linux-aarch64
mkdir -p "$OUT"
tar --no-mac-metadata -cf - Cargo.toml Cargo.lock src tools |
  docker run -i --rm --platform linux/arm64 \
    -v x2-cargo:/usr/local/cargo/registry -v x2-target:/target -e CARGO_TARGET_DIR=/target \
    rust:1-bookworm sh -c '
      mkdir /src && tar -xf - -C /src && cd /src &&
      cargo build --release --bin hub --bin gw --bin node >&2 &&
      tar -cf - -C /target/release hub gw node' |
  tar -xf - -C "$OUT"
