# x2 벤치마크·트러블슈팅

`x2`의 성능 개선, 트러블슈팅, 측정 환경을 정리한 문서다. 더 자세한 내용은 저장소 내부의 문서와 [g.log](https://g-log.pages.dev/) 아티클에서 확인할 수 있다.

## 1. 측정 환경

부하 테스트는 별도 표기가 없는 한 로컬 격리 환경([loadtest/README.md](../../loadtest/README.md))에서 진행했다.

| 항목 | 측정 조건 |
| --- | --- |
| 호스트·VM | Apple M4 Pro(14코어, macOS)·Colima VM(6 vCPU, 2 GiB, `ubuntu:24.04` 컨테이너) |
| 프로세스 자원 제한 | `hub`·`gw`·`node` 각 CPU 1 제한([compose.yaml](../../loadtest/compose.yaml)), `node` 메모리 32 MiB, `gw` 메모리 제한 없음 |
| 부하 생성 | 호스트의 `봇 발생기`와 관측용 Unity 클라이언트가 `<VM 주소>:9003`으로 접속 |
| `sim tick` | 50 ms(20 Hz) |

수치를 확인할 때 다음 전제를 함께 봐야 한다.

- **대역폭 무제한 VM**: 로컬 VM에는 송신 대역폭 상한이 없다. 따라서 아래 수치는 CPU와 메모리 기준 측정치이며, 실제 배포 환경(예: OCI 인스턴스 50 Mbps 대역폭)에서는 송신 대역폭이 먼저 병목이 될 수 있다.
- **클라이언트/봇**: 부하를 발생시키는 `봇`은 이동 `입력`과 `사냥터` 내 1초 주기의 `공격`만 보낸다.

## 2. 성능 개선

| 영역 | 변경 내용 | 핵심 결과 | 상세 |
| --- | --- | --- | --- |
| 송수신 경로 최적화 | `hub`·`gw` `배치 flush`, `엔벨로프 헤드` 분리(`encode_head`) | entity 24개(루프백) instructions `hub` −55%·`gw` −38%·`node` −31%, 128개 끊김 해소 | [측정 기록](../research/2026-12-05-send-path-measurements.md), [g.log](https://g-log.pages.dev/posts/x2/udp-send-receive-optimization) |
| 공간 조회·수신 버퍼 | 8×8 `격자 칸` 색인, UDP 수신 버퍼 4 MiB | entity 6,400개 `node` CPU 97.0% → 9.0%, 수신 드롭 0 | [g.log](https://g-log.pages.dev/posts/x2/loadtest-split-merge-results) |
| `관심 범위` 필터링 | 플레이어 주변 `관심 범위` entity만 전달 | 흩어진 `봇` 150개 `gw` CPU 100% → 12%, 수신 상태 10,000/s → 100/s | [g.log](https://g-log.pages.dev/posts/x2/loadtest-split-merge-results) |
| `gw` 송수신 최적화 | 선택적 `flush`, `sendmmsg`·`recvmmsg` 일괄 호출 | datagram당 CPU 시간 −40% (10.74~11.41 µs → 6.59~6.79 µs) | [g.log](https://g-log.pages.dev/posts/x2/gw-send-path-optimization) |
| 외부 인터넷 UDP 검증 | Data·Fragment·Large(1 MiB) 채널 실측 | OCI 도쿄 왕복 전 채널 무손실·바이트 일치 | [g.log](https://g-log.pages.dev/posts/x2/udp-loss-measurement) |

## 3. 트러블슈팅

### 과부하 시 `gw` OOM 해소

- **증상**: `관심 범위` 필터링 이전 부하 테스트(전체 entity 약 1,045개)에서 `봇` 100개 시점에 `gw` 송신량이 약 8만 datagram/s에서 포화되며 메모리가 30 MiB에서 706 MiB로 급증했고, 125개에서 VM OOM으로 `gw`가 종료됐다.
- **원인**: 프로파일링과 `send_queue_len` 계측 결과, `gw` 앱이 `hub`에서 받은 메시지를 클라이언트마다 하나씩 송신 채널에 넘기면서 봇 100개 기준 755만 항목(843 MiB)이 적체됐다. CPU의 약 30%가 송신 루프의 채널 꺼내기(`select!`)와 큐 적재에 쓰였다.
- **해결**: `gw`가 `hub` 메시지 묶음을 클라이언트별 단일 배치(`Out::SendMany`)로 넘기도록 변경하고, 송신 큐 길이를 지표(`send_queue_len`)로 노출했다.
- **결과**: 봇 75개에서 `gw` CPU가 93% → 59%로 줄었고, 봇 100개에서 `gw` 메모리가 26 MiB(송신 큐 최대 6.5만)로 내려가 봇 125개에서 발생하던 OOM이 해소됐다.

### 클라이언트 시계 드리프트로 인한 5초 주기 순간이동

- **증상**: 로컬 VM 부하 테스트 환경에서 관측용 클라이언트의 `플레이어`가 약 5초(100 tick)마다 5~16칸씩 순간이동했다.
- **원인**: VM의 단조 시계가 호스트보다 약 1.5% 빠르게 진행해, 5초 주기로 재동기화하는 클라이언트의 추정 `hub` 시각이 `입력` 선행 폭(2 tick)보다 뒤처졌다. 그 결과 `node`가 늦은 `입력`을 버리고 `클라이언트 예측`과 서버 상태가 갈라졌다가 재동기화 시점에 한꺼번에 `조정`됐다.
- **해결**: 측정한 오프셋을 다음 묶음까지 미루지 않고 즉시 반영하고 재동기화 주기를 5초에서 1초로 줄였다.
- **결과**: 시계를 0.985배로 늦춘 재현 테스트에서 늦은 `입력`과 `조정`이 0회였다([버그 분석 문서](records/troubleshooting-2026-12-08-client-clock-lags-hub-and-inputs-arrive-late.md)).
