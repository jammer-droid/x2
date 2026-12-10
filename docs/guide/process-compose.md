# 로컬 실행

[process-compose](https://f1bonacc1.github.io/process-compose/)로 서버를 빌드하고 실행한다.

## 처음 한 번

```bash
git config core.hooksPath .githooks   # 커밋 전에 .githooks/pre-commit이 cargo fmt --check를 돌린다
```

## 실행 순서

`process-compose.yaml`이 정한다.

1. `build`가 hub·gw·node를 빌드한다.
2. 빌드가 성공하면 hub가 뜬다. hub가 `hub listening`을 출력하면 gw와 node 4개가 뜬다.
3. 종료 코드가 0이 아닌 프로세스는 다시 실행한다.

클라이언트는 gw의 `127.0.0.1:9003`에 연결된다. Unity 없이 서버 쪽 경로만 확인할 때는 `cargo run --example gw_client`를 쓴다. 명령은 `examples/gw_client.rs`의 doc 주석에 있다.

서버를 띄운 뒤 `cargo run -p x2-game --bin bots -- 127.0.0.1:9003 8 4`를 실행하면 봇 8개가 맵의 4번 사냥터로 걸어가 그 안에서 1초마다 공격한다. 마지막 인자를 빼면 봇마다 spawn 자리에서 가장 가까운 사냥터로 간다. 몬스터를 잡으면 봇의 닉네임과 경험치가 출력된다. Ctrl-C로 봇 연결을 닫는다.

월드 보스에 집결하려면 `cargo run -p x2-game --bin bots -- 127.0.0.1:9003 8 7`을 실행한다. 7번 사냥터는 시작 마을 남쪽 길의 (495, 463) 둘레다.

## 실행 명령어

```bash
# 실행 - TUI 함께 열림(TUI 빠져나오기는 F10)
process-compose up

# 실행 - TUI 없이(콘솔에 바로 출력)
process-compose up -t=false

# 실행 상태 확인
process-compose process list -o wide

# 실행 중인 process-compose에 TUI로 붙기
process-compose attach

# 프로세스 하나만 멈추기 & 실행하기
process-compose process stop node-1
process-compose process start node-1

# 종료
process-compose down
```

## 설정

- 프로세스마다 `--config <path>`로 TOML 설정을 읽는다. 로컬은 `config/`의 `hub.toml`, `gw.toml`, `node-<replica>.toml`을 쓰고, replica를 늘리면 파일도 더한다.
- 키는 hub와 gw는 `src/bin/`의, node는 `src/node.rs`의 `Config`에 있다.
- 파일이 없으면 `127.0.0.1` 기본 주소로 뜬다. 다만 gw의 기본값에는 맵 파일이 없어 클라이언트가 맵을 받지 못한다.

## 맵과 spawn 목록

사냥터를 늘릴 때는 `game/src/map.rs`의 사냥터 목록에 한 줄을 더한다. 사냥터나 타일, NPC 배치를 바꾼 뒤 `cargo run --bin map`을 실행한다. 맵은 `config/map.bin`으로, spawn 목록은 `config/spawns.bin`으로 쓴다. gw는 맵 파일을 클라이언트에 보내고([ADR 0017](../adr/0017-gw-sends-the-map-file-to-a-client-on-connect.md)), hub는 시작할 때 spawn 목록을 읽는다([ADR 0021](../adr/0021-game-spawns-come-from-a-file-hub-reads-at-start.md)).

## 로그

- process-compose의 로그는 `up`으로 실행했을 때 기본적으로 TUI의 로그 윈도우에서 확인할 수 있다.
- `up -t=false`로 실행하면 TUI 없이 stdout으로 터미널에서 로그를 확인할 수 있다.
- yaml 파일에 `log_location`을 지정하면 지정한 파일에 로그를 작성한다.

### x2 VM에서

VM에서는 systemd로 process-compose를 서비스로 실행한다. systemd에 등록한 서비스는 별도의 터미널이 없기 때문에 systemd는 서비스의 stdout을 journald에 연결한다.(`StandardOutput=journal`)

그래서 서버 VM에서는 `log_location`을 따로 작성하지 않고, `journald`에 있는 로그를 사용한다.
