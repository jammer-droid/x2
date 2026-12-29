# X2 게임 지식 참조 계약

X2 서버와 게임 동작은 항상 `docs/specs/`를 최우선 기준으로 삼는다. 현행 게임 지식·버전·권리는 공용 `gk` 배포본에서만 확인한다. X2에서는 배포본을 직접 수정하지 않는다. 지식 보강·원본 대조·독립 검수·재배포는 독립 `game-knowledge` 저장소에서 수행한다.

## 공용 배포본 조회

1. `gk root`가 실패하거나 반환한 디렉터리가 없으면 즉시 조회를 중단한다. 다른 사본이나 개발 저장소로 대체하지 않는다.
2. `gk doctor --installation`으로 배포본 무결성과 지식 스냅샷을 확인한다. 확인에 실패하면 조회를 중단한다.
3. `$(gk root)/harness.json`에서 하네스 커밋(`.harness.commit`)과 지식 버전(`.knowledge.knowledge_version`)을 확인한다.
4. `$(gk root)/knowledge/`에서 개념과 근거를 찾는다. `knowledge/references/*.md`의 frontmatter에서 `source_id`를 읽고 `$(gk root)/references/catalog.json`에서 `documents[].id`가 일치하는 항목을 찾는다. 해당 항목의 `rights_profile`을 키로 `rights_profiles`를 조회하고 근거 문서의 frontmatter `rights`와 대조해 이용 조건을 확인한다.

## 워크스페이스

X2 전용 `.gks/` 도입 여부는 X2-341 리포트 실험 후 결정한다. 지금은 초기화하지 않는다. 워크스페이스가 필요한 `gk status`, `gk search`, `gk concept`, `gk references`, `gk related`, `gk knowledge verify`와 `gk skill show gks`가 안내하는 런타임 절차 전체는 현행 조회 절차에서 제외한다.
