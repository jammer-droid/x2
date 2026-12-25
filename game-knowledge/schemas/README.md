# 지식과 제작 데이터 계약

Pydantic 모델은 `tools/contracts.py`에 정의한다. JSON Schema는 같은 모델에서 내보낸다. 문서는 YAML 또는 JSON frontmatter를 사용하며 `---`는 줄 전체가 구분자일 때만 닫힌다. 중복 필드는 값이 같더라도 오류다.

| 계약 | 역할 |
| --- | --- |
| Concept | 한·영 별칭, 적용·회피 조건, 단위가 있는 파라미터, 근거와 관계를 기록한다. `dimensions: [any]`와 빈 `genres`는 특정 표현·장르에 한정하지 않음을 뜻한다. |
| Reference | `source_id`로 카탈로그의 개별 자료를 가리킨다. URL과 권리는 카탈로그와 일치해야 한다. 원문 위치, 관측, 해석, 재사용 원리를 구별한다. |
| Specification | `knowledge_refs`는 학습 근거다. 실제 제작 재료는 `generation_inputs`에 별도로 지정하고 명시적 허용을 검사한다. 상업 사용이면 두 권한이 모두 허용되어야 한다. |
| Experiment | 고정 조건과 증거를 기록한다. 실행 증거가 없으면 개선을 확정하지 않고 deferred로 남긴다. |
| Skill | Agent Skills의 이름·설명과 입력·절차·도구·출력·검증·종료 조건을 갖는다. |

```sh
uv run --project game-knowledge python game-knowledge/tools/library.py validate --originals
uv run --project game-knowledge python game-knowledge/tools/library.py validate-spec game-knowledge/schemas/examples/undecided-action.yaml
```

`read_frontmatter(path)`는 metadata 사전을, `parse_frontmatter(text)`는 metadata와 본문을 반환한다. `load_documents(root)`는 ID별 metadata·path·body를 반환한다. `validate_spec(path_or_mapping, root, catalog=None, documents=None)`는 오류 문자열 목록을 반환한다. 오류 목록이 비어 있으면 구조·참조·권한 검사에 통과한 것이며 게임 실행 가능성과 재미를 입증하지는 않는다.

[미정 차원 예시](examples/undecided-action.yaml), [변경 예시](examples/variation.yaml), [판단 보류 기록](examples/experiment-deferred.yaml), [실제 Skill](../skills/design-mechanic/SKILL.md)는 실제 플레이 결과를 주장하지 않는다. Concept과 Reference의 실제 예시는 `knowledge/`에서 같은 검증을 받는다.

## 행동 조합 설계안

에이전트는 행동 조합을 구조화해 검사할 때만 [설계안](composed-design.md)을 `tools/brief.py --design PATH`에 전달한다. 일반 프로토타입에는 이 절차가 필수가 아니다. [입력 예시](designs/aerial-cut.yaml)와 [입력 스키마](design-input.schema.json)는 이 선택 사항에 해당한다. CLI는 검사한 설계안을 [Specification](specification.schema.json)에 보존하며, 기존 명세에는 `design`이 없어도 된다.
