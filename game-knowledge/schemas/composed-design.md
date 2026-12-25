# 행동 조합 설계안

에이전트는 여러 행동의 상태·시간·근거를 구조화해 검사할 때 `--design`을 선택한다. 일반 프로토타입에는 이 절차가 필수가 아니다.

```mermaid
flowchart LR
    request[자연어 요청] --> design[의도와 근거를 담은 설계안]
    design --> review[의미와 근거 리뷰]
    review --> check[CLI 조합과 권한 검사]
    check --> output[Specification과 다섯 부분 브리프]
    check --> blocked[오류 또는 핵심 미해결]
```

[점프 중 공격 예시](designs/aerial-cut.yaml)는 도약 중에만 공격을 시작하고 착지하면 그 tick의 접촉 검사 전에 공격을 취소하는 실험안이다. 이 예시는 로컬 원본 `ex-walking-06`과 `saltmire-hitbox`를 사용한다. 다음 명령은 `game-knowledge/`에서 설계안과 브리프를 확인한다.

```sh
uv run python tools/brief.py --design schemas/designs/aerial-cut.yaml
```

## 입력과 출력

CLI는 [입력 스키마](design-input.schema.json)에 맞는 YAML/JSON을 읽는다. 입력은 `hypothesis`, `preserve`, `change`, `visual`, `constraints`와 아래 `design`을 갖는다. 제작 재료와 상업 사용을 생략하면 `generation_inputs: []`, `commercial_use: false`가 적용된다. CLI가 도구 가용성을 확인하고 최종 명세 ID를 정한다. 요청을 명령행에도 쓰면 `design.request`와 원문 그대로 일치해야 한다.

| 설계 필드 | 의미 |
| --- | --- |
| `request`, `intents` | 원문과 필수 의도 `{id, text, targets}`를 담는다. 각 행동은 직접 또는 상호작용을 통해 의도에 연결된다. |
| `actors`, `signals` | 주체마다 `states`에 축별 가능한 값을, `initial`에 모든 축의 초깃값을 선언한다. 신호는 ID에 의미를 연결한다. |
| `tick_rate_hz`, `parameters` | 공통 시간 기준은 양의 유한 수다. 파라미터는 `id`, `value`, `unit`, `min`, `max`, `provenance`를 갖는다. |
| `actions` | 행동마다 주체, 입력과 발동·종료·취소 신호, 상태, 기간, 정수 우선순위, 판정 사건과 시간창, `concepts`를 기록한다. `parameters`는 기간과 창 외에 쓰는 파라미터 ID다. |
| `interactions` | 각 항목은 `id`, 순서가 있는 두 행동 ID `actions`, `policy`, `description`을 갖는다. |
| `measurements` | 각 항목은 `scenario`, `observe`, `expected`, `question`을 갖는다. 관측 대상에는 행동에서 쓰는 사건 ID(`events`), 상태 축(`states`, 예를 들어 `player.motion`), 파라미터 ID(`parameters`) 중 하나 이상을 지정한다. |
| `unresolved` | 각 항목은 질문 `question`, 핵심 여부 `critical`과 영향받는 `intents`, `actions`, `tools` 중 하나 이상을 갖는다. 핵심 질문이 남아 있으면 CLI가 명세를 쓰지 않는다. |

CLI는 명세에 `design`을 보존하고 `gameplay`, `knowledge_refs`, `acceptance`를 만든다. `validate_spec`은 세 필드를 설계와 다시 대조한다. 브리프는 `what`, `how`, `bake`, `observe`, `judge`로 나뉜다. 기존 명세에는 `design`이 없어도 된다.

## 행동과 시간

행동의 `entry`는 시작 조건, `running`은 진행 상태, `finish`와 `cancel`은 종료와 취소 뒤 상태다. 행동은 명시하지 않은 축을 유지한다. `start`가 없으면 `input`이 발동 신호이고 `end`가 없으면 `duration` 만료가 정상 종료다. 취소를 허용하는 행동은 종료와 구별되는 취소 신호와 취소 뒤 상태를 함께 지정한다.

수치와 경계는 불리언을 제외한 유한 수이며 `min ≤ value ≤ max`를 만족한다. tick 단위의 값과 경계는 정수다. 기간과 시간창은 정수 tick 또는 tick 파라미터 ID를 쓴다. 검증기는 행동 시작 기준 `[start, end)`가 `0 ≤ start < end ≤ duration`을 만족하는지 검사한다. 판정기는 종료·취소 tick부터 새 사건을 만들지 않는다.

같은 주체의 모든 행동 쌍에는 정책을 하나씩 지정한다.

- `concurrent`는 진행 중 같은 축의 충돌과 한 행동의 종료·취소가 다른 행동의 진행 상태를 깨는 조합을 거부한다.
- `exclusive`는 동시에 시작하려는 행동 중 우선순위가 큰 행동을 선택하고 동률을 거부한다. 진행 중인 행동은 새 요청으로 대체되지 않는다. 취소가 완료된 뒤 새 입력으로 다시 시도할 수 있다.
- `after`는 앞 행동의 정상 종료마다 뒤 행동의 새 입력과 발동을 한 번만 허용한다. 취소는 인정하지 않으며 자동 발동하지 않는다. 검증기는 선행 순환과 같은 주체의 복귀·진입 상태 불일치를 거부한다.

검증기는 초기 상태와 각 행동이 만들 수 있는 축별 값으로도 진입할 수 없는 행동을 거부한다. 실제 신호 순서, 여러 축의 동시 도달 가능성, 취소와 재입력 결과는 실행 검증에서 확인한다.

## 근거와 변형

각 행동은 Concept ID를 선택한다. `sources`로 범위를 좁히면 선택한 자료가 해당 행동의 근거여야 하고 각 Concept에 근거가 하나 이상 남아야 한다. CLI가 로컬 원본 또는 Reference의 경로와 원문 위치를 찾는다. 제작 입력은 학습 근거와 별도로 카탈로그의 허용 여부를 확인한다.

파라미터의 `concept_parameter: {concept, parameter}`는 직접 연결한 Concept 파라미터와 같은 단위를 요구한다. 검증기는 단위를 변환하지 않는다.

- 원문 값의 `provenance`는 `{kind: source, source_id, locator}`다. 검증기는 선택한 자료에서 Reference에 기록된 위치, 텍스트 원본의 실제 문자열 또는 줄 범위(`L112-L115`), 로컬 PDF의 페이지(`p.6`)를 확인한다. PDF 페이지 검사는 Poppler의 `pdfinfo`가 필요하다.
- 실험값의 `provenance`는 `{kind: experiment, rationale}`다. 독립 리뷰가 원문이 해당 수치를 뒷받침하는지, 가설과 선택 이유가 타당한지 판단한다.

변형은 `--design` 대신 기존 명세를 `--base`로 읽고 `--preserve`, `--change`, `--parameters`를 지정한다. CLI는 원본을 보존하고 실제로 달라진 값의 근거만 실험 제안으로 바꾼다. CLI는 상태·신호·표현·권리·측정 조건을 유지하고 도구 가용성을 다시 확인한다.
