# 게임 계층은 따로 둔 crate이고, node 바이너리는 게임 crate에 있다

0009가 미뤄 둔 crate 나누기를 게임을 새로 쓰기 전에 한다. 게임 crate(`game/`, 패키지 `x2-game`)가 게임 상태 proto의 생성 코드, `Game` 구현, node 바이너리를 갖고 `x2`에 의존한다. `x2`는 어떤 게임도 모른다. node 프로세스에서 게임을 뺀 나머지(설정, hub 접속, 종료 코드)는 `x2::node::run`에 두고, 게임 crate의 `main`은 게임을 넘겨 그것을 부른다. node 바이너리가 `x2`에 남으면 `x2`가 게임에 의존해 순환한다.

## Considered Options

- 모듈로 두기(0009의 지금까지): 게임이 `x2`의 비공개 항목을 쓸 수 있어 계층의 경계를 컴파일러가 지키지 않는다.
- 프로세스를 나눠 IPC로 잇기: 게임을 다른 언어로 쓰거나 따로 재시작할 수 있지만, sim tick마다 월드 보기를 직렬화해 넘기는 구간이 생긴다.
- 동적 라이브러리로 나눠 node가 읽어 들이기: 실행 중에 게임을 갈아 끼울 수 있지만, Rust ABI가 고정이 아니라 C ABI 경계를 따로 설계해야 한다.

## Consequences

- workspace의 `default-members`에 게임 crate를 넣는다. 루트에서 `cargo build --bin node`와 `cargo test`가 지금 명령 그대로 게임 crate까지 본다.
- 게임 proto의 스키마는 `tools/protogen/proto`에 남고, 생성한 Rust 코드만 게임 crate로 간다.
- 게임을 하나 더 만들면 crate와 node 바이너리가 하나씩 더 생긴다.
