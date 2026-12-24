# 백엔드 인증과 Connect Token 설계안

이 문서는 X2-285에서 검토한 미구현 설계다. 현재 동작은 [연결 수립](../specs/networking/connection.md)과 [배포](../specs/deployment.md)를 따른다.

## 계정과 웹 백엔드

계정 인증, Connect Token HTTPS 발급, 향후 게임 데이터 영속화를 맡는 웹 백엔드는 게임 서버(`hub`·`gw`·`node`)와 별도 프로세스로 분리하고, 같은 저장소의 `backend/`에 ASP.NET Core(.NET)로 구현한다. 인증은 Supabase Auth(Unity 데스크톱 클라이언트 PKCE + `127.0.0.1` loopback callback, 1차 Google OAuth)에 위임하고, 백엔드는 Supabase JWT를 검증해 Supabase Postgres `accounts` 테이블에서 64비트 `account_id`를 발급한다. Unity 클라이언트가 이미 C#이라 언어를 늘리지 않으면서 인증·ORM 등 웹 백엔드 확장에 유리하고, 같은 저장소에 두어 Connect Token 바이너리 스펙과 공유 테스트 벡터를 Rust `gw`와 함께 검증할 수 있다. `계정`은 `닉네임`([entity 생명주기](../specs/world/entity-lifecycle.md))과 분리 유지해 향후 1계정 다캐릭터 확장을 막지 않는다.

### 다른 선택을 피한 이유

- Rust(`axum`)로 통일: 기존 배포·관측 재사용과 crate 공유는 유리하지만, 계정·영속화 등 웹 기능이 커질수록 인증·ORM·마이그레이션 조립 비용이 크다.
- 자체 ID/비밀번호 인증 + OCI DB: OAuth 흐름과 비밀번호 저장을 직접 구현해야 한다.
- 계정에 고유 닉네임 1개 고정 귀속: 초기 닉네임 온보딩과 NPC 충돌 동기화가 함께 필요하고 다캐릭터 확장에 제약이 생긴다.

### 운영 제약

- 게임 접속은 Connect Token과 패킷 AEAD를 모두 도입한 뒤에만 공개한다. 기존 호스트 내부 구성을 유지하고 앞단에 OCI NLB나 별도 공개 `gw`를 둔다.
- 백엔드 빌드·배포는 게임 서버의 단일 버전 배포([계층과 메시지](../specs/architecture.md))와 분리하고, `app` 호스트에서 Docker 없이 독립 프로세스로 실행한다.
- 1계정 1세션 중복 접속 차단은 현재 단일 `gw`의 `PeerTable`에서 `account_id`로 검사하며 `hub` 프로토콜은 바꾸지 않는다.

## UDP 연결과 인증

[연결 수립](../specs/networking/connection.md)의 평문 `crc32`·8바이트 `token` 경로를 제거하고, `udp::serve`·`udp::connect`를 `netcode 1.03` 암호 조합(`XChaCha20-Poly1305` Connect Token + `HChaCha20` 연결 키 파생 + `ChaCha20-Poly1305` 패킷 AEAD + 64비트 sequence nonce + 256-entry replay window) 단일 경로로 통일한다. 사설망(`gw↔hub`, `node↔hub`)과 테스트·`봇 발생기`도 암호화 우회 모드 없이 내부·테스트 공유키로 Connect Token을 자체 생성해 같은 경로를 탄다. 핸드셰이크는 [연결 수립](../specs/networking/connection.md)의 stateless challenge를 유지해 `request` 단계에 half-open 매핑을 두지 않고, `challenge token`을 `response`의 연결 키 암호화 바깥에 실어 서버 시작 키로 복호화한 뒤 검증한다.

### 다른 선택을 피한 이유

- 사설망(`gw↔hub`, `node↔hub`)은 평문 유지: `net::udp` 안에 평문·암호화 두 패킷 포맷과 핸드셰이크 분기를 영구히 유지·테스트해야 한다.
- `netcode 1.03`의 half-open encryption mapping: `response` 전체를 암호화할 수 있지만 `request` 시점에 서버 메모리에 주소별 상태를 두어야 한다.
- 12B nonce `ChaCha20-Poly1305`로 Connect Token 암호화: .NET 표준 라이브러리만으로 동작하지만 백엔드가 무상태 랜덤 nonce를 안전하게 발급하기에 여유가 작다.

### 운영 제약

- Connect Token 수명은 30초(`max_connect_token_lifetime = 30`)이며, `response` 승인 시점에 토큰 HMAC을 1회용 `consumed` 이력에 기록하고 서버 시작 시각 이전 발급 가능 토큰(`expire - 30s <= server_start_time`)은 거절한다.
- 백엔드와 `gw`는 호스트 키 파일의 32바이트 대칭키를 공유하고, `gw`는 `[현재 키, 이전 키]` 최대 2개 키로 복호화를 시도해 무중단 키 회전을 지원한다.
