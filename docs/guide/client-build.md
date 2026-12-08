# 클라이언트 빌드

Unity 프로젝트 `client/x2-visualizer`는 `Assets/Scripts/X2Client.cs`가 네이티브 플러그인(`src/ffi.rs`)을 불러 gw에 연결된다. 명령은 저장소 루트에서 실행한다.

## 네이티브 플러그인

플러그인은 `Cargo.toml`을 바꾸지 않고 따로 빌드해 Unity 프로젝트에 복사한다. 플러그인을 다시 빌드하면 Unity에도 새로 반영해야 한다.

```sh
cargo rustc --lib --release --crate-type cdylib && cp target/release/libx2.dylib client/x2-visualizer/Assets/Plugins/
```

## macOS 앱

플러그인을 복사하고 Unity Editor로 프로젝트를 열어 둔 상태에서 실행한다. 결과물은 `client/x2-visualizer/Build/x2.app`이다.

```sh
(cd client/x2-visualizer && unity command build run --output-path Build/x2.app --confirm)
unity command build status   # 빌드가 끝났는지 확인
```

## 접속

로그인 화면에서 닉네임과 캐릭터 스프라이트를 고른다. 화면 대신 HTTP로 로그인하고 조작하는 방법은 [agent control API](agent-control-api.md)에 있다.
