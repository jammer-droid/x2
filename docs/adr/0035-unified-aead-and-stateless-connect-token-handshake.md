# 모든 UDP 링크를 Connect Token 기반 AEAD 단일 경로로 통일하고 stateless challenge를 유지한다

Status: planned (X2-285)

[0005](0005-stateless-handshake.md)의 평문 `crc32`·8바이트 `token` 경로를 제거하고, `udp::serve`·`udp::connect`를 `netcode 1.03` 암호 조합(`XChaCha20-Poly1305` Connect Token + `HChaCha20` 연결 키 파생 + `ChaCha20-Poly1305` 패킷 AEAD + 64비트 sequence nonce + 256-entry replay window) 단일 경로로 통일한다. 사설망(`gw↔hub`, `node↔hub`)과 테스트·`봇 발생기`도 암호화 우회 모드 없이 내부·테스트 공유키로 Connect Token을 자체 생성해 같은 경로를 탄다. 핸드셰이크는 [0005](0005-stateless-handshake.md)의 stateless challenge를 유지해 `request` 단계에 half-open 매핑을 두지 않고, `challenge token`을 `response`의 연결 키 암호화 바깥에 실어 서버 시작 키로 복호화한 뒤 검증한다.

## Considered Options

- 사설망(`gw↔hub`, `node↔hub`)은 평문 유지: `net::udp` 안에 평문·암호화 두 패킷 포맷과 핸드셰이크 분기를 영구히 유지·테스트해야 한다.
- `netcode 1.03`의 half-open encryption mapping: `response` 전체를 암호화할 수 있지만 `request` 시점에 서버 메모리에 주소별 상태를 두어야 한다.
- 12B nonce `ChaCha20-Poly1305`로 Connect Token 암호화: .NET 표준 라이브러리만으로 동작하지만 백엔드가 무상태 랜덤 nonce를 안전하게 발급하기에 여유가 작다.

## Consequences

- Connect Token 수명은 30초(`max_connect_token_lifetime = 30`)이며, `response` 승인 시점에 토큰 HMAC을 1회용 `consumed` 이력에 기록하고 서버 시작 시각 이전 발급 가능 토큰(`expire - 30s <= server_start_time`)은 거절한다.
- 백엔드와 `gw`는 호스트 키 파일의 32바이트 대칭키를 공유하고, `gw`는 `[현재 키, 이전 키]` 최대 2개 키로 복호화를 시도해 무중단 키 회전을 지원한다.
