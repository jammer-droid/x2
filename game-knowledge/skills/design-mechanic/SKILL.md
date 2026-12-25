---
name: design-mechanic
description: 게임 메커닉의 입력·상태·타이밍·판정과 검증 조건을 로컬 근거로 설계한다.
---

# design-mechanic

## 입력

에이전트는 사용자의 자연어 요청과 유지할 조건을 읽고, 프로젝트 동작에는 저장소의 관련 스펙을 우선한다.

## 절차

1. 에이전트는 요청 원문을 보존하고 필수 행동과 상호작용을 나눈다. 에이전트는 행동별로 Concept의 적용·회피 조건을 찾고 분석에 적힌 조건·단위·예외를 원문과 대조한다.
2. 에이전트는 주체별 초기 상태와 입력·발동·종료·취소 신호를 정하고, 행동마다 상태 전이·기간·판정 사건과 시간창을 기록한다. 같은 주체의 행동 쌍에는 에이전트가 동시 진행·배타적 선택·선행 행동의 정상 종료 중 한 조건을 정하고 충돌과 취소의 처리 순서를 밝힌다.
3. 에이전트는 유지할 조건과 바꿀 변수를 나누고 가설을 세운다. 에이전트는 같은 입력을 재생할 시나리오마다 관측할 상태·사건·수치, 기대 결과와 사람이 판단할 질문을 정한다.

## 도구

에이전트는 `game-knowledge/`에서 아래 예시의 검색어와 ID를 실제 행동에 맞게 바꿔 실행한다.

```sh
uv run python tools/search.py search '공격이 가볍다'
uv run python tools/search.py get_concept hitstop
uv run python tools/search.py find_references hitstop
```

## 출력

에이전트는 사용자 요구, 원문에서 관측한 사례, 이번 설계의 선택과 미해결 조건을 구분해 전달한다. 구조화된 명세가 필요하면 에이전트는 [조합 규격](../../schemas/composed-design.md)에 따라 임시 YAML 또는 JSON을 직접 작성한다.

- 에이전트는 `design.request`에 요청 원문을 보존하고 `intents[].targets`에 행동·상호작용 ID를 연결한다. 각 행동은 `concepts`에 Concept ID를, 근거를 좁힐 때는 `sources`에 해당 원문 ID를 담는다.
- 에이전트는 [입력 예시](../../schemas/designs/aerial-cut.yaml)의 형식만 참고하고 실제 요청에 맞게 행동과 수치·단위·범위를 정한다. 수치의 `provenance`는 원문값이면 `{kind: source, source_id, locator}`, 실험값이면 `{kind: experiment, rationale}`로 구분한다.

## 검증

에이전트는 경계 직전·경계·직후와 중복 사건의 예상 결과를 검토한다. 독립 검토자는 요청 원문과 각 의도·행동, 근거의 실제 위치와 수치, 관측 기준을 대조한다.

## 종료 조건

에이전트는 미확인 근거와 그 영향을 밝힌다. 필수 행동이나 제약을 결정할 수 없으면 에이전트는 명세 저장을 보류한다. 명세가 필요하면 에이전트는 나머지 질문과 영향받는 대상을 `unresolved`에 남기고 [build-generation-brief](../build-generation-brief/SKILL.md)로 이어간다.
