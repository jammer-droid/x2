## 부하 시험 환경

hub, gw, node를 프로세스마다 Linux 컨테이너로 실행한다.

- 바이너리는 `cargo zigbuild`로 만든 `target/aarch64-unknown-linux-gnu/release`를 컨테이너에 마운트한다. 처음 한 번 `rustup target add aarch64-unknown-linux-gnu`.
- 설정은 `loadtest/config/`에 있다. bind는 `0.0.0.0`, 붙는 주소의 호스트 이름은 compose 서비스 이름이다.
- 같은 compose에서 Prometheus(`loadtest/prometheus.yml`)와 Grafana가 뜬다. 주소는 로컬 지표와 같다(`docs/guide/monitoring.md`). `monitoring/compose.yaml`과 포트가 겹쳐 하나씩 띄운다.
- 시험 도구는 컨테이너 안에서 돈다. 호스트에서 붙으면 VM의 UDP 포트 포워딩이 측정에 섞인다.

```sh
cargo zigbuild --release --target aarch64-unknown-linux-gnu --bins --example batch_check && docker compose -f loadtest/compose.yaml up -d
docker compose -f loadtest/compose.yaml run --rm batch_check gw   # 또는 client
docker compose -f loadtest/compose.yaml down
```

- `cargo zigbuild --release --target aarch64-unknown-linux-gnu`: zig를 링커로 써서 macOS에서 aarch64 Linux용 release 바이너리를 만든다.
  - `--bins`는 hub, gw, node를, `--example batch_check`는 시험 도구를 함께 만든다. 결과는 `target/aarch64-unknown-linux-gnu/release`(batch_check는 그 아래 `examples/`)다.
- `docker compose -f loadtest/compose.yaml up -d`: hub, gw, node-0..3, Prometheus, Grafana 컨테이너를 백그라운드(`-d`)로 띄운다.
  - batch_check는 `profiles: [tool]`이라 `up`으로는 뜨지 않는다.
- `docker compose -f loadtest/compose.yaml run --rm batch_check gw`: batch_check 컨테이너를 한 번 띄워 돌리고, 끝나면 컨테이너를 지운다(`--rm`).
  - `gw`는 hub에 gw로 붙어 hub→gw 링크를, `client`는 gw에 클라이언트로 붙어 gw→client 링크를 잰다. 붙을 주소는 `config/batch_check.toml`에서 읽는다.
  - 뒤에 숫자를 주면 spawn할 entity 수다(기본 128). 판정이 실패면 exit 1이다.
- `docker compose -f loadtest/compose.yaml down`: 컨테이너와 compose가 만든 네트워크를 지운다.
