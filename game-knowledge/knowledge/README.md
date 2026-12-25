# 주제별 읽기

라이브러리는 개념 문서에서 구현 조건을 배우고, 출처별 분석에서 사례와 한계를 대조하도록 구성한다. 각 경로는 왼쪽부터 읽는다. [출처별 분석 목차](references/README.md)는 저자와 원문 제목으로 모든 분석 문서를 찾는 진입점이다.

## 만들고 싶은 동작에서 시작하기

| 질문 | 학습 경로 | 결정할 부분 |
| --- | --- | --- |
| 이동과 점프 조작감을 개선하려면 | [가속과 감속](core/acceleration.md) → [이동과 발판 충돌](references/celeste-physics-article.md) → [가변 점프](core/variable-jump.md) → [코요테 타임](core/coyote-time.md) → [입력 버퍼](core/input-buffer.md) | 출발·제동과 입력 관용의 허용 범위를 따로 정한다. |
| 대시로 공격을 피하게 하려면 | [대시](core/dash.md) → [무적 시간](core/invincibility.md) → [대시 사례](references/cobo-dash-article.md) | 이동·충전·무적·예약 입력의 종료 시점을 구분한다. |
| 구르기로 총알을 피하고 착지에 빈틈을 두려면 | [회피 구르기](core/dodge-roll.md) → [구르기 사례](references/ps-gungeon.md) → [무적 시간](core/invincibility.md) | 이동 종료, 피해 허용, 다음 행동의 허용 시점을 따로 정한다. |
| 적의 공격을 쳐내고 반격하게 하려면 | [패링과 반격 기회](core/parry.md) → [막기·밀치기와 패링](references/sega-demon-slayer-guard-parry-manual.md) → [개발자 인터뷰](references/gd-what-goes-into-good-parry.md) | 패링할 수 있는 공격, 실패 비용, 무적과의 우선순위, 반격 입력 시점을 정한다. |
| 탄환을 튕겨 보내려면 | [탄환 반사 예제](references/phaser-parry-counter-tutorial.md) → [패링](core/parry.md) → [연속 충돌 감지](core/continuous-collision.md) | 표시 영역과 판정 범위, 입력 허용 시간, 반사탄이 돌아온 뒤의 효과를 나눈다. |
| 근접 공격의 판정을 만들려면 | [근접 공격](core/melee-attack.md) → [히트박스와 피격 판정](core/hit-detection.md) → [공격 구간 데이터](references/rivals2-attack-windows.md) | 도형의 활성 시간, 중복 적중, 우선순위를 정한다. |
| 점프 중 공격과 착지를 연결하려면 | [공중 공격과 착지](core/airborne-attack.md) → [가변 점프](core/variable-jump.md) → [공격 취소](core/animation-cancel.md) | 점프 궤적을 유지할지, 착지와 타격이 겹치면 무엇을 먼저 처리할지 정한다. |
| 화살을 조준해 쏘거나 연사하려면 | [투사체 발사와 조준](core/projectile.md) → [Unreal의 충돌과 수명](references/unreal-implementing-projectiles.md) → [오브젝트 풀](core/object-pool.md) → [히트 판정](core/hit-detection.md) | 발사 간격, 비행 궤적, 첫 충돌과 수명 종료 시점을 결정한다. |
| 빠른 탄환이 얇은 벽을 통과한다면 | [연속 충돌 감지](core/continuous-collision.md) → [고정 게임 루프](core/fixed-timestep.md) → [히트 판정](core/hit-detection.md) | 시작 겹침, 중심선과 반지름의 차이, 이동 중 첫 충돌과 검사 비용을 비교한다. |
| 공격을 도중에 취소하게 하려면 | [애니메이션 캔슬](core/animation-cancel.md) → [행동의 부담과 보상](references/critpoints-commitment.md) → [God of War 취소 사례](references/gd-combat-canceled.md) | 조작 복귀를 빠르게 할 때 공격의 위험과 이전 판정이 어떻게 바뀌는지 검증한다. |
| 타격감과 공격 무게감을 개선하려면 | [히트스톱](core/hitstop.md) → [넉백](core/knockback.md) → [카메라 흔들림](core/camera-shake.md) → [타격 레이어](core/impact-layers.md) → [접근성](core/accessibility.md) | 실제 진행 정지와 그림의 자세 정지를 구분하고 입력·중력 복구를 확인한다. |
| 적 공격이 공정하게 읽히게 하려면 | [공격 예고](core/anticipation.md) → [실루엣](core/silhouette.md) → [Dark Souls 공격 사례](references/gd-dark-souls-anatomy.md) | 예고의 명료함과 반응할 시간, 학습할 여지를 함께 조절한다. |
| 적이 장애물을 돌아 쫓다가 포기하게 하려면 | [적 추적과 장애물 우회](core/pursuit.md) → [경로 탐색](core/pathfinding.md) → [행동 트리](core/behavior-tree.md) | 시야, 이동할 수 있는 길, 마지막 목격 위치와 추적 중단 조건을 구분한다. |
| 같은 메커닉을 2D·3D로 표현하려면 | [공통 규칙과 표현](core/representation.md) → [MDA](core/mda.md) → 아래 표현별 경로 | 그림의 동일성보다 준비·판정·회복과 이동 소유권을 비교한다. |
| 화면 정보가 많아 읽기 어렵다면 | [HUD 정보 위계](core/hud-hierarchy.md) → [주변시 HUD](references/gd-hud-peripheral.md) → [목표 명료성](references/xag-109-objective-clarity.md) | 즉시 필요한 상태와 잠시 뒤 읽어도 되는 정보를 나눈다. |
| 색과 효과를 줄여도 플레이하게 하려면 | [접근성](core/accessibility.md) → [대비](references/xag-102-contrast.md) → [추가 단서](references/xag-103-additional-cues.md) | 색·소리·효과 하나에만 필수 정보를 맡기지 않는다. |

## 표현별로 확인하기

| 경로 | 학습 문서 | 검증할 차이 |
| --- | --- | --- |
| 2D 캐릭터 | [스프라이트 피벗과 프레임 정렬](2d/sprite-pivot.md) → [Unity 피벗 속성](references/unity-sprite-editor-reference.md) → [Aseprite Slice](references/aseprite-slices.md) | 셀 크기·투명 여백·피벗 원점과 단위를 구분한다. |
| 2D 타격 효과 | [단발 파티클](2d/particle-burst.md) → [Effekseer 베기 효과](references/effekseer-hit.md) → [전투 VFX 사례](references/gd-vfx-ludology.md) | 발생 시점·수명·반복 여부와 화면 가독성을 비교한다. |
| 3D 이동 | [루트 모션](3d/root-motion.md) → [Unity 루트 모션](references/unity-root-motion.md) → [Unreal 보폭 조절](references/unreal-pose-warping-stride.md) | 몸체 이동의 중복 적용과 보폭·속도 불일치를 구분한다. |
| 3D 애니메이션 공유 | [리타게팅](3d/retargeting.md) → [Unreal 체인 설정](references/unreal-retarget-bipeds.md) → [Speed Planting](references/unreal-fix-foot-sliding.md) → [Timeline Foot IK](references/unity-timeline-foot-ik.md) | 기준 자세, 비율, 발 고정, 지면 대응은 서로 다른 문제다. |

엔진별 기능은 문서에 표시된 버전과 전제를 확인한다. 다른 엔진의 속성 이름이 비슷해도 원점·시간 단위·갱신 방식이 같다고 가정하지 않는다.

## 구현 구조를 고르기

| 문제 | 읽을 문서 | 선택의 비용 |
| --- | --- | --- |
| 렌더 속도가 시뮬레이션을 바꾼다 | [고정 게임 루프](core/fixed-timestep.md) → [시간 간격 분석](references/gaffer-timestep.md) → [Lockstep](references/gaffer-lockstep.md) | 고정 간격과 플랫폼 간 결정성은 별도 보장이다. 과부하 정책도 필요하다. |
| 행동 상태의 조건이 얽힌다 | [유한 상태 머신](core/state-machine.md) | 상태 진입·종료를 명확히 하되 독립된 축의 조합 폭증을 피한다. |
| 사건을 나중에 처리해야 한다 | [이벤트 큐](core/event-queue.md) | 전달 지연·순서·처리 중 재발생 고리를 관리한다. |
| 반복 생성 비용이 크다 | [오브젝트 풀](core/object-pool.md) | 초기화 책임·고갈 정책·미사용 메모리를 함께 비교한다. |
| 적의 행동 선택을 구조화한다 | [행동 트리](core/behavior-tree.md) → [BehaviorTree.CPP 기초](references/btcpp-intro-basics.md) → [Unreal 행동 트리](references/unreal-behavior-tree-overview.md) | 실행·중단·재평가 방식은 구현별로 다르다. |
| 장애물과 비용을 고려해 이동한다 | [그래프와 A*](core/pathfinding.md) | 휴리스틱보다 먼저 실제 이동 가능한 그래프와 비용을 확인한다. |
| 규칙 변경의 목적이 불명확하다 | [MDA](core/mda.md) → [조작감의 요소](references/swink-game-feel.md) | 규칙 변경, 관측 행동, 경험 평가를 각각 기록한다. |

## 원본과 에셋 찾기

- [로컬 원본 목차](../LOCAL-INDEX.md)는 저장된 책·PDF·코드·문서를 연다.
- [개별 에셋 카탈로그](../references/assets.md)는 바로 쓸 수 있는 CC0 에셋의 용도를 비교한다. 대용량 파일은 별도로 내려받지 않았다.
- [출처별 이용 조건](../references/rights.md)은 원본·코드·에셋의 권리 범위를 설명한다. 분석 전용 레퍼런스를 찾을 때도 이 문서에서 시작한다.
- [출처별 분석 목차](references/README.md)는 원본 전체를 저장하지 않은 자료까지 저자와 제목으로 찾는다.

분석 문서는 원문 관측과 적용 가설을 구분한다. 검증 시나리오는 확인해야 할 결과이며 게임을 실행해 얻은 성과로 읽지 않는다. 원본이 있는 경우에는 개념 문서의 전제와 원문의 해당 절을 함께 대조한다.
