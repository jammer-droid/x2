# 코딩 표준

코드를 쓰고 리뷰할 때 따르는 규칙이다. 무엇을 왜 만드는지는 `docs/plans/plan.md`, 용어는 `GLOSSARY.md`를 따른다.

## package 경계

- 실행 파일은 얇게 둔다. `main.rs`는 조립만 하고 로직은 `crates/`에 둔다.
- package는 그것을 처음 쓰는 슬라이스에서 만든다. 빈 package를 미리 만들어 두지 않는다.

`crates/`로 빼는 기준

- 통신 양쪽이 똑같이 알아야 하는 것
- 실행 파일 2개 이상이 쓰는 것
- 소켓 없이 단위 테스트할 순수 로직

한 프로세스만 쓰는 것(`gw`의 세션 테이블, `bot`의 시나리오)은 그 실행 파일 package 안에 둔다.

## 의존 방향

- `bins → crates`만 있고 반대는 없다.
- `x2-core`는 다른 `x2-*` crate에 의존하지 않는다.
- `x2-sim`은 `x2-net`에 의존하지 않는다. 소켓 없이 단위 테스트한다.
- `x2-net`은 `x2-host`에 의존하지 않는다. 종료 신호는 future로 받는다.
- `x2-host`는 `x2-sim`과 `x2-mesh`에 의존하지 않는다. 실행 파일이 직접 조립한다.

## workspace와 의존성

- 최상위 `Cargo.toml`의 `[workspace.dependencies]`에 버전을 한 번만 적고, 각 package는 `.workspace = true`로 받는다.
- 쓰는 crate는 아래 표에 있는 것만 쓴다. 표에 없는 crate가 필요하면 먼저 표에 더한다.

| 용도 | crate |
|---|---|
| 비동기 실행, 종료 토큰 | `tokio`, `tokio-util` |
| 로그 | `tracing`, `tracing-subscriber` |
| 지표 | `metrics`, `metrics-exporter-prometheus` |
| 설정 | `serde`, `toml` |
| 직렬화 | `prost`, `prost-build` |
| 바이트 버퍼 | `bytes` |
| 수학 | `glam` |
| 난수(bot 입력) | `rand` |
| 오류 | `anyhow`(실행 파일), `thiserror`(라이브러리) |
| 테스트용 임시 파일(dev 전용) | `tempfile` |

## 테스트

- 단위 테스트는 소켓 없는 순수 로직의 경계 조건에 쓴다. 번호 순환, handoff 상태 전이, 격자 경계, `x2-host`의 수명주기 순서(시간을 멈춘 tokio 테스트)가 그 예다.
- `x2-host`가 프로세스로서 하는 일(종료 신호, 종료 코드, 설정 오류)은 실제 실행 파일을 띄워 확인한다. 예: `bins/server/tests/process.rs`.
- mock으로 엮는 통합 테스트는 `bot` 프로세스가 대신한다.
