# 앱 메시지는 protobuf로 정의하고 생성 코드를 커밋한다

gw·hub·node와 Unity 클라이언트가 주고받는 메시지(payload)는 계층마다 `tools/protogen/proto/`의 `.proto` 파일 하나에 protobuf로 정의하고, Rust와 C# 코드는 그 스키마에서 생성한다. 월드 계층은 `x2.proto`이고, 게임 계층은 게임마다 파일 하나(`visualizer.proto` 등)다(0009). 서버와 클라이언트의 언어가 달라 손으로 짜면 메시지마다 코덱이 두 벌 생기고, 메시지가 늘수록 두 구현을 맞추는 일이 병목이 된다. 종류 구분은 엔벨로프 `Packet`의 `oneof`가 한다. `net`은 계속 `Bytes`만 나르고, 채널은 보내는 코드가 고른다.

X2-1은 protobuf를 손으로 짠 형식과 크기로 비교하려고 미뤄 두었다. 이 결정의 근거는 크기가 아니라 두 언어의 코드를 한 스키마에서 만드는 것이다.

## Considered Options

- 손으로 짠 big-endian 코덱, 첫 바이트로 종류 구분: 메시지가 적을 때는 가장 작지만, 같은 레이아웃을 Rust와 C#에 두 번 쓰고 어긋나도 알려주는 것이 없다.
- FFI에서 Rust가 풀어 `#[repr(C)]` 구조체로 넘기기: C# 코덱은 없어지지만 구조체 레이아웃을 두 언어에 맞춰 써야 하고, 클라이언트가 보내는 메시지가 생기면 다시 두 벌이 된다.
- 서버의 `build.rs`에서 생성(`prost-build` + `protox`): 서버 빌드가 생성 단계에 묶이고, C#은 따로 생성해야 해서 생성 방법이 둘로 갈린다.

## Consequences

- 생성기와 스키마는 workspace 멤버 `tools/protogen`에 함께 둔다. `cargo run -p protogen`이 Rust(`src/proto/`)와 C#(`client/x2-visualizer/Assets/Scripts/Proto/`) 코드를 함께 쓴다. `.proto` 읽기와 C# 생성은 `protoc-bin-vendored`에 든 `protoc`가, Rust 생성은 `prost-build`가 한다. cargo 말고 설치할 것이 없다.
- 서버는 `prost`만 의존하고, 생성된 Rust 파일을 평범한 소스로 컴파일한다. 서버 빌드와 배포 머신은 생성기를 모른다.
- 엔벨로프(`Update`, `EntityState`, `FromClient`, `ToClient`)는 protogen이 Rust에 `encode_head`도 생성한다. `Packet`에 담은 그 메시지를 payload 필드 앞까지 쓰고, 보내는 쪽이 payload를 그 뒤에 이어 써서 payload를 따로 인코딩했다가 다시 쓰지 않는다. 손으로 쓰면 필드 번호가 `.proto`와 Rust 두 곳에 적히므로 생성한다. 어느 필드가 payload인지는 스키마에 없어 protogen의 `HEADS` 목록에 적고, 목록의 필드가 스키마에 없으면 protogen이 실패한다. 보내는 형식은 protobuf 그대로이고 필드 번호는 `.proto`에만 적힌다. 클라이언트는 엔벨로프를 만들지 않아 C#에는 생성하지 않는다.
- 메시지를 더할 때: 월드 계층 메시지는 `x2.proto`에 `message`를 쓰고 `Packet`의 `oneof`에 한 줄을 넣는다. 엔벨로프면 `HEADS`에도 한 줄을 넣는다. 게임 상태는 그 게임의 `.proto`에 쓰고 `Update.state`에 싣는다. `Packet`에는 넣지 않는다. 새 게임의 `.proto`는 protogen의 스키마 목록과 `x2::proto`의 하위 모듈에 한 줄씩 더한다 → `cargo run -p protogen` → `.proto`와 생성된 Rust·C# 파일을 한 커밋에 묶는다. 생성을 빠뜨려도 옛 코드로 빌드가 되므로, 이 커밋 규칙이 유일한 안전장치다.
- 모든 프로세스가 같은 버전으로 돌므로 필드 번호는 자유롭게 다시 매긴다. 지운 번호를 `reserved`로 남기지 않는다(0011).
- proto3는 값이 0인 필드를 보내지 않아 메시지 길이가 값에 따라 바뀐다. `net`의 패킷 헤더와 메시지 헤더는 직접 만든 고정 길이 코덱으로 둔다. `MAX_MESSAGE_LEN`과 배칭 계산이 고정값이어야 한다.
- Unity에는 `protoc`에 맞는 버전의 `Google.Protobuf.dll`을 `Assets/Plugins/`에 넣는다.
