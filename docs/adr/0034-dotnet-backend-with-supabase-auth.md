# 백엔드는 같은 repo의 ASP.NET Core로 두고, 인증과 계정 저장은 Supabase를 쓴다

Status: planned (X2-285)

계정 인증, Connect Token HTTPS 발급, 향후 게임 데이터 영속화를 맡는 웹 백엔드는 게임 서버(`hub`·`gw`·`node`)와 별도 프로세스로 분리하고, 같은 저장소의 `backend/`에 ASP.NET Core(.NET)로 구현한다. 인증은 Supabase Auth(Unity 데스크톱 클라이언트 PKCE + `127.0.0.1` loopback callback, 1차 Google OAuth)에 위임하고, 백엔드는 Supabase JWT를 검증해 Supabase Postgres `accounts` 테이블에서 64비트 `account_id`를 발급한다. Unity 클라이언트가 이미 C#이라 언어를 늘리지 않으면서 인증·ORM 등 웹 백엔드 확장에 유리하고, 같은 저장소에 두어 Connect Token 바이너리 스펙과 공유 테스트 벡터를 Rust `gw`와 함께 검증할 수 있다. `계정`은 `닉네임`([0027](0027-nicknames-are-known-to-the-world-layer-and-the-hub-checks-them.md))과 분리 유지해 향후 1계정 다캐릭터 확장을 막지 않는다.

## Considered Options

- Rust(`axum`)로 통일: 기존 배포·관측 재사용과 crate 공유는 유리하지만, 계정·영속화 등 웹 기능이 커질수록 인증·ORM·마이그레이션 조립 비용이 크다.
- 자체 ID/비밀번호 인증 + OCI DB: OAuth 흐름과 비밀번호 저장을 직접 구현해야 한다.
- 계정에 고유 닉네임 1개 고정 귀속: 초기 닉네임 온보딩과 NPC 충돌 동기화가 함께 필요하고 다캐릭터 확장에 제약이 생긴다.

## Consequences

- 백엔드 빌드·배포는 게임 서버의 단일 버전 배포([0011](0011-all-processes-run-one-version.md))와 분리하고, `app` 호스트에서 Docker 없이 독립 프로세스로 실행한다.
- 1계정 1세션 중복 접속 차단은 현재 단일 `gw`의 `PeerTable`에서 `account_id`로 검사하며 `hub` 프로토콜은 바꾸지 않는다.
