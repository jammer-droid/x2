# 시나리오 1: 분할과 병합

분할과 병합 동안 전체 entity 수가 그대로이고 2를 넘은 tick 공백이 없는가?

| 실행 | 커밋 | VM | 프로세스 제한(선언) | 처음 구역 배치(선언) | spawn(선언) | 판정 | 어긴 기준(단계) | 단계별 elapsed(초) | 시간 제한 | 이양 중 tick 공백 | entity 수 보존 | 회고 |
| -- | -- | -- | -- | -- | -- | -- | -- | -- | -- | -- | -- | -- |
| 20261208-225822-split-merge | 4e0ae68 | 4 CPU, 2 GiB | node마다 CPU 1, 메모리 32 MiB | 구역 하나, 소유 node 하나, 대기 node 둘 | NPC 200을 16곳에 나눠 spawn 요청 | 실패 | 시간 제한(3) | 0.5 / 1.0 / 60.1 / – / – | 실패 (1: 0, 2: 0, 3: 1) | 판정 불가 | 판정 불가 | [X2-157](https://linear.app/outpost1/issue/X2-157#comment-04970257) |
| 20261208-225952-split-merge | 4e0ae68 | 4 CPU, 2 GiB | node마다 CPU 1, 메모리 32 MiB | 구역 하나, 소유 node 하나, 대기 node 둘 | NPC 200을 16곳에 나눠 spawn 요청 | 실패 | 시간 제한(4) | 0.5 / 0.5 / 1.0 / 60.1 / – | 실패 (1: 0, 2: 0, 3: 0, 4: 1) | 통과 (3: 0) | 통과 (3: 0, 4: 0) | [X2-157](https://linear.app/outpost1/issue/X2-157#comment-04970257) |
| 20261208-234429-split-merge | 1f43d84 | 6 CPU, 2 GiB | hub, gw, node마다 CPU 1, node마다 메모리 32 MiB | 구역 하나, 소유 node 하나, 대기 node 둘 | NPC 200을 16곳에 나눠 spawn 요청 | 통과 | – | 0.5 / 0.5 / 1.5 / 0.5 / 0.5 | 통과 (1: 0, 2: 0, 3: 0, 4: 0, 5: 0) | 통과 (3: 0, 5: 0) | 통과 (3: 0, 4: 0, 5: 0) | [X2-157](https://linear.app/outpost1/issue/X2-157#comment-04970257) |
