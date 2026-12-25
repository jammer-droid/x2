---
{
  "id": "pursuit",
  "type": "Concept",
  "title": "적 추적과 장애물 우회",
  "aliases": [
    "추적",
    "추격",
    "적 추적",
    "적 AI",
    "몬스터 추적",
    "플레이어 추격",
    "쫓아오기",
    "따라가기",
    "따라오기",
    "시야",
    "시야 차단",
    "장애물 우회",
    "추적 중단",
    "경로 재탐색",
    "목표 도달",
    "빈 경로",
    "경로 추종",
    "마지막 목격 위치",
    "pursuit",
    "enemy chase",
    "follow target",
    "line of sight",
    "last known position",
    "path following",
    "NavigationAgent2D"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [],
  "goals": [
    "추적자가 확인한 정보만으로 접근할 위치를 정하고, 시야를 잃은 뒤 추적을 중단할 조건을 정한다."
  ],
  "applicable_when": [
    "적이 플레이어를 발견해 장애물을 돌아 접근하고 시야를 잃으면 제한된 시간만 뒤쫓아야 할 때"
  ],
  "avoid_when": [
    "항상 목표 위치를 공유해야 하는 아군 동행에 시야 상실 규칙까지 적용할 때",
    "시야를 가리는 물체와 이동을 막는 지형을 구별할 수 없을 때"
  ],
  "related": [
    {
      "type": "uses",
      "target": "pathfinding"
    },
    {
      "type": "uses",
      "target": "state-machine"
    },
    {
      "type": "implemented_by",
      "target": "behavior-tree"
    }
  ],
  "parameters": [
    {
      "id": "sight_radius",
      "unit": "px",
      "description": "2D에서 표적 중심을 감지하는 최대 거리"
    },
    {
      "id": "stop_distance",
      "unit": "px",
      "description": "표적이 보일 때 접근을 멈추는 중심 간 거리"
    },
    {
      "id": "move_speed",
      "unit": "px/s",
      "description": "경로를 따를 때의 이동 속력 상한"
    },
    {
      "id": "memory",
      "unit": "tick",
      "description": "목격 후 마지막 위치로 계속 이동할 수 있는 경과 시간의 상한"
    },
    {
      "id": "path_desired_distance",
      "unit": "px",
      "description": "2D 경로에서 다음 경유점으로 넘어가는 허용 거리"
    },
    {
      "id": "target_desired_distance",
      "unit": "px",
      "description": "2D 이동 목표에 도착한 것으로 보는 허용 거리"
    },
    {
      "id": "path_max_distance",
      "unit": "px",
      "description": "2D 경로에서 벗어나도 재탐색하지 않는 최대 거리"
    }
  ],
  "validation": [
    "시야만 차단한 맵과 이동만 막은 맵에서 목격 위치 갱신과 경로를 비교한다.",
    "목표 도달, 경로 없음, 기억 만료와 재발견이 각각 어떤 상태로 전이하는지 확인한다.",
    "경로를 따르는 동안과 끝난 뒤의 다음 위치 조회 횟수, 목표 재설정 횟수, 실제 공격 요청을 비교한다."
  ],
  "evidence": [
    "ex-follow-01",
    "ex-raycast-01",
    "red-blob-pathfinding-python",
    "game-ai-pro-6",
    "godot-navigationagent2d-class",
    "godot-using-navigationagents"
  ]
}
---

# 적 추적과 장애물 우회

추적자는 표적을 볼 수 있는지 판단하고, 알고 있는 위치까지 갈 수 있는 경로를 따라간다. 시야를 잃은 뒤 목적지를 어떻게 정하고 언제 추적을 멈출지는 경로 탐색과 별개다.

## 로컬 원문에서 확인한 역할

- [Single follower의 `Follower.prototype.update`](../../originals/ex-follow-01/ex-follow-01.js)는 목표까지 거리가 32 px를 **초과**하면 목표 방향으로 250 px/s의 속도를 지정하고, 32 px 이하이면 속도를 0으로 만든다. 함수는 장애물과 시야를 검사하지 않는다.
- [Line of sight의 `update`, `getWallIntersection`](../../originals/ex-raycast-01/ex-raycast-01.js)은 사람과 공 사이 선분을 직사각형 벽의 네 변과 대조한다. 함수는 시작점에 가장 가까운 교점 또는 `null`을 반환하고 예제는 결과를 색과 선으로 표시한다. 이 선분만으로 캐릭터 폭이 통과할 수 있는지 알 수 없다.
- [Red Blob의 Python 구현](../../originals/red-blob-pathfinding-python/implementation.py)에서 `SquareGrid.neighbors`는 상하좌우 중 범위 안이고 벽이 아닌 칸만 남긴다. `a_star_search`는 누적 비용과 맨해튼 거리 추정을 더해 탐색한다. `reconstruct_path`는 목표에 도달하지 못했으면 빈 목록을, 시작과 목표가 같으면 시작 칸 하나를 반환한다.

[Game AI Pro 6장 PDF](../../originals/game-ai-pro-6/GameAIProOnlineEdition2021_Chapter06_Flooding_the_Influence_Map_for_Chase_in_Dishonored_2.pdf)에서 Laurent Couvidou는 Dishonored 2의 **시야 상실 후 목적지 선택**을 다룬다.

| PDF 위치 | 관찰한 조건과 한계 |
| --- | --- |
| 2쪽 그림 1, 3~4쪽 §3 | 마지막 방향을 직선으로 연장하면 벽 앞에서 추적이 너무 일찍 끝났다. 대안은 마지막 목격 칸에서 이웃으로 값을 퍼뜨리고, 뒤쪽에는 전파를 막는 경계를 둔다. 알고리즘은 양수인 칸들의 가중 중심을 구하고 그 점이 해당 영역 밖이면 가장 가까운 양수 칸을 고른다. |
| 4~6쪽 §3·§4, 표 1 | 전파는 새 칸이 없거나 한 단계에서 새로 가열되는 칸이 상한을 **초과**하거나 최대 단계에 도달하면 끝난다. 게임 사례의 상한은 단계당 25칸이고 최대 단계는 난이도별 20·30·40이다. 넓은 공간은 복도보다 일찍 전파가 끝날 수 있다. 이 수치는 추적 시간이나 이동 tick 수를 뜻하지 않는다. |
| 6~7쪽 §5 | NPC는 높은 우선순위의 새 자극을 받으면 계산을 다시 시작하고 직접 보거나 접촉하면 교전으로 돌아간다. 뒤쪽 경계는 실제로 갈 수 있는 출구까지 후보에서 제외할 수 있다. |

## Godot 2D에서 경로 종료와 목표 도달 구분하기

[NavigationAgent2D XML](../../originals/godot-navigationagent2d-class/godot-navigationagent2d.xml)은 Godot 엔진 `master` 커밋 `1d0a6fe97e8e`에서 이 클래스를 실험적 API로 표시한다. [Using NavigationAgents](../../originals/godot-using-navigationagents/godot-navigationagents.rst)의 Pathfinding·Pathfollowing 절은 godot-docs `master` 커밋 `a272665d4463`을 기준으로 한다.

| 질문 | XML에서 확인한 조건 |
| --- | --- |
| 목적지까지 경로가 이어지는가 | `is_target_reachable()`은 현재 경로의 도달 가능한 끝점인 `get_final_position()`과 요청한 목표 사이 거리가 `target_desired_distance` 범위 안인지 검사한다(54~58·98~102행). |
| 캐릭터가 목표에 도착했는가 | `is_target_reached()`는 캐릭터 자신이 목표의 허용 거리 안에 들어왔는지 검사한다(104~108행). |
| 현재 경로가 끝났는가 | `is_navigation_finished()`는 도달 가능한 목표에 도착해도, 도달 불가 목표로 가는 마지막 경유점에서 멈춰도 참이다. 목표에 도달하면 `target_reached` 신호가 `navigation_finished` 직전에 발생한다(91~96·260~279행). |

튜토리얼 27·44~72행에 따르면 스크립트가 전역 좌표로 `target_position`을 지정하면 에이전트가 새 경로를 요청한다. 경로를 따라갈 때는 스크립트가 물리 갱신마다 먼저 완료 여부를 확인하고, 완료 전까지만 `get_next_path_position()`을 **한 번** 호출한다. 이 함수는 내부 진행 상태를 갱신한다. 부모 캐릭터를 실제로 움직이는 일은 이동 코드가 맡는다. 완료 뒤에도 계속 호출하면 캐릭터가 제자리에서 떨릴 수 있다.

XML 189~193·228~235행에서 경유점 허용 거리(`path_desired_distance`), 경로 이탈 한도(`path_max_distance`), 목표 허용 거리(`target_desired_distance`)의 기본값은 각각 20·100·10이다. 캐릭터는 한 물리 갱신에 이동하는 거리에 비해 허용 거리가 너무 작으면 경유점을 지나쳐 되돌아갈 수 있고, 경로 이탈 한도를 넘으면 경로를 다시 요청한다. 공격 사거리는 이 세 값에 포함되지 않는다.

튜토리얼의 Pathfollowing common problems(76~91행)는 맵 동기화 전 경로가 비어 있을 때 에이전트가 경로를 완료로 처리할 수 있다고 설명한다. 경로가 없으면 `get_next_path_position()`은 부모 자신의 좌표를 반환한다(XML 73~77행). 매 프레임 새 경로를 요청하면 첫 경유점이 앞뒤로 바뀌어 캐릭터가 왕복할 수 있다. XML 9~10행은 경유점 도착 신호 안에서 즉시 경로 갱신을 호출하면 재귀할 수 있다고 경고한다.

## 마지막 목격 위치만 쓰는 설계 가설

한 표적을 쫓는 2D 적을 가정한다. 이 설계는 시야 밖에서 표적의 행선지를 예측하지 않는다.

1. **발견과 접근** — 적은 매 tick에 감지 거리 이내의 표적이 보일 때만 위치와 목격 tick을 갱신한다. 시야를 가리는 벽이 둘 사이에 있으면 표적은 보이지 않는다. 적은 몸체가 지나갈 수 있는 길로 접근한다. 적은 표적이 보이고 거리가 정지 거리 이하이며 공격 경로가 열려 있을 때만 멈춰 공격을 요청한다. 공격 준비 중에는 추적 이동을 잠그고, 공격이 취소되거나 끝나면 시야와 거리를 다시 평가한다.
2. **우회와 대기** — 이동기는 맵 동기화 뒤에 첫 경로를 요청하고 목적지 칸이나 통행 가능 지형이 바뀌면 새 경로를 찾는다. 몸체 폭을 반영한 경로가 비었거나 도달 불가 목표의 마지막 경유점에서 끝나면 적은 이동을 멈춘다. 적은 경로 종료 신호만으로 공격하지 않는다.
3. **상실과 종료** — 적은 표적이 안 보이면 마지막 목격 위치로만 이동한다. 적은 그 위치에 도착하거나 마지막 목격 후 경과 시간이 `memory` 이상이면 경로와 기억을 지우고 대기로 돌아간다. 적은 만료 판정 전에 새 목격을 처리한다. 추적자가 사망하면 이동과 공격 요청은 즉시 취소된다.

## 실험 조건과 예상 결과

- 검증자는 Red Blob의 격자 구현으로 5×3 실험 맵을 만들고 (0, 1)에 추적자를, (4, 1)에 감지 거리 안의 표적을 둔다. 칸마다 비용은 1이고 정지 거리는 한 칸보다 짧다. 이동만 막는 투명 장애물이 (2, 1)에 있으면 상하좌우 경로의 비용은 6이다. 같은 열의 위아래까지 막으면 `reconstruct_path`는 빈 경로를 반환하고 적은 전진하거나 공격하지 않아야 한다.
- 검증자는 마지막 목격 tick을 10, `memory`를 4로 두고 도착 전에 시야를 가린다. 가려진 표적이 좌우 어디로 가든 tick 13까지 목적지는 같아야 한다. tick 14에 재발견하면 적은 새 위치를 기록하고, 여전히 가려졌으면 추적을 중단해야 한다.
- 검증자는 정지 거리의 직전·경계·직후에 표적을 놓는다. 장애물이 없으면 적은 경계까지 공격을 요청하고 경계를 넘으면 접근한다. 시야가 가려지면 거리만으로 새 공격을 요청할 수 없다.
- 검증자는 맵 동기화 전 빈 경로에서 캐릭터가 공격하지 않고 동기화 뒤 다시 경로를 요청하는지 확인한다.
- 검증자는 일직선 위의 목표를 100 px, 목표 허용 거리를 5 px로 둔다. 경로 끝이 97 px이고 캐릭터가 0 px에 있으면 목표에 갈 수 있지만 아직 도착하지 않았다. 벽 때문에 경로가 70 px에서 끝나면 캐릭터가 그곳에 도착해도 목표 도달은 거짓이고 경로 종료만 참이어야 한다.
- 검증자는 고정 목표와 정적 맵에서 진행 중인 물리 갱신 5회와 종료 후 3회를 기록한다. 목표 설정은 처음 한 번, 다음 위치 조회는 진행 중 5회, 종료 후 0회여야 한다. 검증자는 매번 목표를 다시 설정한 대조군에서 경로 요청 수와 진행 방향 반전 횟수를 비교한다.

이 조건과 기대값은 조합을 검증할 실험안이다. 실제 플레이 결과는 확인하지 않았다.
