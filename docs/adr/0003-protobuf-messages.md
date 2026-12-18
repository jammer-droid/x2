# 앱 메시지는 protobuf로 정의하고 생성 코드를 커밋한다

Status: active

gw·hub·node와 Unity 클라이언트가 주고받는 앱 메시지는 계층별 `.proto` 파일(`x2.proto`, 게임별 `.proto`)에 정의하고, 생성한 Rust·C# 코드를 저장소에 커밋한다. 서버(Rust)와 클라이언트(C#)의 언어가 달라 수동 코덱을 두 벌 유지하면 메시지가 늘수록 어긋남과 동기화 비용이 병목이 된다. `net`은 계속 `Bytes`만 나르고, 종류 구분은 `Packet`의 `oneof`가 맡는다.

## Considered Options

- 수동 바이너리 코덱: 크기는 가장 작지만 Rust·C# 두 벌이 어긋나도 컴파일러가 잡지 못한다.
- FFI에서 `#[repr(C)]` 구조체로 넘기기: 양방향 메시지가 생기면 결국 두 언어 레이아웃을 따로 맞춰야 한다.
- `build.rs`에서 빌드 시 생성: 서버 빌드가 생성 도구에 묶이고 C# 생성 경로와 갈린다.

## Consequences

- 생성 도구(`tools/protogen`)가 Rust·C# 코드와 엔벨로프 zero-copy용 `encode_head`를 함께 생성하므로, `.proto` 변경 시 생성 코드를 같은 커밋에 묶는다.
- 모든 프로세스가 같은 버전으로 돌므로([0011](0011-all-processes-run-one-version.md)) 필드 번호를 `reserved`로 남기지 않고 자유롭게 재사용한다.
- proto3는 값이 0인 필드를 생략해 길이가 변하므로, 고정 길이 헤더가 필요한 `net` 패킷·메시지 헤더는 자체 고정 코덱으로 둔다.
