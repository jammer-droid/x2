# 게임 계층은 따로 둔 crate이고, node 바이너리는 게임 crate에 있다

Status: active

[0009](0009-world-layer-and-game-layer.md)의 계층 경계를 컴파일러 수준에서 강제하기 위해 게임 계층을 별도 crate(`x2-game`)로 분리한다. 게임 crate가 게임 상태 proto 생성 코드, `Game` 구현, `node` 바이너리를 소유하고 `x2`에 단방향 의존한다. `x2`는 게임에 무관한 `node::run`만 제공해 순환 의존을 막는다.

## Considered Options

- 단일 crate 내 모듈 분리: 게임 코드가 `x2` 비공개 항목에 접근할 수 있어 경계가 쉽게 흐려진다.
- 별도 프로세스 IPC: 언어 독립성은 얻지만 매 sim tick 월드 뷰 직렬화 비용이 든다.
- 동적 라이브러리 로딩: Rust ABI가 고정되지 않아 별도 C ABI 경계를 설계해야 한다.

## Consequences

- `x2`는 어떤 게임 구현도 알지 못하며, 새 게임을 추가하면 crate와 `node` 바이너리가 하나씩 늘어난다.
- 게임 `.proto` 스키마는 `tools/protogen/proto`에 두고 생성된 Rust 코드만 게임 crate로 출력한다([0003](0003-protobuf-messages.md)).
