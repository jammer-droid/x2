# gw는 로드밸런서 뒤로 늘리고, hub는 구역으로 샤딩한다

Status: active

gw는 연결 목록 외 상태가 없고 payload를 풀지 않으므로 로드밸런서 뒤에 여러 대를 둔다. 반면 hub는 entity table, 권한 판정, tick 시계([0006](0006-hub-clock-tick-sync.md))를 가지므로 패킷이 임의의 hub로 가면 권한 판정이 깨진다. 따라서 hub는 구역 배치를 나눠 hub마다 자기 구역만 맡는 샤딩으로 늘린다.

현재는 hub를 하나로 두되, 추후 샤딩 시 재작성을 피하도록 구역 배치 설정·gw의 hub 주소 목록·월드/게임 계층 분리([0009](0009-world-layer-and-game-layer.md)) 이음매만 먼저 둔다.

## Considered Options

- hub 앞에도 로드밸런서 배치: 해시 분배로는 entity `Update`가 해당 구역을 맡은 hub로 가는 것을 보장할 수 없다.
- 주소를 환경변수·위치 인자로 전달: 한 호스트에 여러 프로세스가 뜰 때 이름 충돌과 인자 순서 결합이 생긴다. 인스턴스별 TOML 설정 파일로 통일한다.

## Consequences

- hub 샤딩 시 hub 간 시계 동기화, hub 경계 이양, gw의 다중 hub 연결은 필요해질 때 별도 ADR로 다룬다.
- 무중단 교체는 node에만 보장하며([0010](0010-zone-handoff-at-a-future-tick.md)), hub나 gw 재시작 시에는 연결이 끊긴다.
