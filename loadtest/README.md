## 부하 시험 환경

hub, gw, node를 프로세스마다 Linux 컨테이너로 실행한다.

- 바이너리는 `cargo zigbuild`로 만든 `target/aarch64-unknown-linux-gnu/release`를 컨테이너에 마운트한다. 처음 한 번 `rustup target add aarch64-unknown-linux-gnu`.
- 설정은 `loadtest/config/`에 있다. bind는 `0.0.0.0`, 붙는 주소의 호스트 이름은 compose 서비스 이름이다.
- 같은 compose에서 Prometheus(`loadtest/prometheus.yml`)와 Grafana가 뜬다. 주소는 로컬 지표와 같다(`docs/guide/monitoring.md`). `monitoring/compose.yaml`과 포트가 겹쳐 하나씩 띄운다.
- 호스트의 Unity 클라이언트는 `<VM 주소>:9003`으로 붙는다. VM 주소는 `colima start --network-address`로 띄운 VM의 `colima list` ADDRESS다.
- [분할]과 [병합]은 게임 주소 대신 hub의 TCP 운영자 입구를 쓴다. [병합]은 합칠 두 구역의 줄에서 차례로 누른다. compose는 이 포트를 루프백에만 열며, Unity의 Operator Host와 Operator Port 기본값은 `127.0.0.1`, `9004`다.
- gw는 로컬 실행과 같은 맵(`config/map.bin`)을 보내고, hub는 같은 spawn 목록(`config/spawns.bin`)을 읽는다. `batch_check`가 세는 EntityState에는 그 NPC와 몬스터의 것도 들어간다.
- [증설]을 누르면 아직 뜨지 않았거나 끝난 node 서비스 하나가 시작된다. 기본 서비스 넷 외에 node-4~7을 더 띄울 수 있다. 분할은 대기 node 둘을 쓰고, 구역을 넘긴 node는 끝나 다시 뜨지 않는다. hub 설정에 `[launcher]`가 없어 대기 node는 [증설]로만 채운다(docs/adr/0025).

```sh
# zig를 링커로 사용해 aarch64 Linux용 release 바이너리 생성
cargo zigbuild --release --target aarch64-unknown-linux-gnu --bins --example batch_check

# hub, gw, node, Prometheus, Grafana 컨테이너 백그라운드 실행
docker compose -f loadtest/compose.yaml up -d

# batch_chcek 컨테이너를 실행하고 끝나면 바로 지운다.
docker compose -f loadtest/compose.yaml run --rm batch_check gw   # 또는 client

# yaml로 생성한 컨테이너 종료. 증설한 node-4~7도 함께 끝낸다.
docker compose -f loadtest/compose.yaml --profile "*" down
```
