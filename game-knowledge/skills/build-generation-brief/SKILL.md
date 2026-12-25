---
name: build-generation-brief
description: 행동 설계나 기준 명세의 수치 변형을 검증하고 다섯 부분의 제작 브리프를 만든다.
---

# build-generation-brief

## 입력

구조화된 명세가 필요하면 에이전트는 [design-mechanic](../design-mechanic/SKILL.md)으로 자연어 요청에서 설계 파일을 직접 만든다. 수치 변형에는 기존 명세와 고정 조건, 변경 이유, 파라미터별 새 값이 필요하다.

## 절차

1. 에이전트는 [이용 조건](../../references/rights.md)과 카탈로그를 확인하고 학습 근거와 제작 입력(`generation_inputs`)을 분리한다. 제작 입력은 명시적인 제작 허용이 필요하고 상업용은 상업 사용 허용도 필요하다. 조합 명세에서 `--commercial`은 파일에 `commercial_use: true`가 있어야 한다.
2. 에이전트는 새 행동 조합을 `--design PATH`로 전달한다. 수치만 바꾸면 에이전트는 `--base PATH`에 기준 명세 또는 명세가 포함된 CLI 출력 전체를 전달하고 `--preserve`, `--change`, `--parameters`를 함께 지정한다. CLI는 `--design`과 변형 옵션의 혼용을 거부한다.
3. 조합 명세에서 CLI는 요청 원문을 파일에서 읽는다. 별도 인자는 공백까지 `design.request`와 같아야 한다. 설계 없는 기존 점프 또는 대시·근접 공격 명세의 변형에는 해당 단순 요청을 인자로 준다.

## 도구

에이전트는 `game-knowledge/`에서 [생성·변형 명령](../../README.md#명세와-실험)의 경로와 값을 실제 설계에 맞게 바꾼다. `--spec-out NEW`는 명세만 새 파일에 저장한다. 저장한 명세는 에이전트가 `uv run python tools/library.py validate-spec NEW`로 다시 검사한다.

## 출력

에이전트는 JSON의 `specification`과 `brief`의 목표(`what`), 동작 규칙(`how`), 제작 계획(`bake`), 관측 계획(`observe`), 판단 기준(`judge`)을 전달한다. 에이전트는 선택한 근거(`evidence`)와 검색 후보(`search_matches`)를 구분한다.

## 검증

에이전트는 브리프의 요청·행동·수치·관측 기준이 명세와 일치하는지 확인한다. 수치 변형에서는 기존 파라미터 하나 이상이 실제로 달라져야 한다. 조합 명세의 변형에서 에이전트는 `base_prototype`이 기준 ID인지, 바꾼 값에만 `--change`가 실험 근거로 기록됐는지 확인한다.

## 종료 조건

검증이 실패하면 에이전트는 오류를 바로잡거나 해결할 조건을 알린다. 성공해도 에이전트는 미확정 표현과 도구·에셋 제약을 밝힌다. CLI는 씬을 베이킹하거나 실행하지 않는다. 실행 증거가 없으면 에이전트는 채택·기각을 보류한다.
