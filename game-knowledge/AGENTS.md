# 게임 개발 자료 사용

에이전트는 [학습 목차](knowledge/README.md)와 [README](README.md)에서 시작한다. 프로젝트 동작은 저장소의 스펙을 우선하며 이 라이브러리는 설계 근거와 학습 자료를 제공한다.

1. 에이전트는 `tools/search.py search`로 질문을 검색하고 `get_concept`, `find_references`로 적용 조건과 원문 위치를 확인한다. 필요하면 에이전트는 `get_related`로 범위를 넓힌다.
2. 메커닉 설계에는 에이전트가 [design-mechanic](skills/design-mechanic/SKILL.md)으로 요청을 행동과 상호작용으로 나눈다. 에이전트는 원문의 조건·단위·예외를 대조하고 사용자 요구, 사례의 관측 사실, 실험 가설을 구분한다.
3. 에이전트는 [이용 조건](references/rights.md)과 카탈로그에서 제작 입력의 명시적 허용을 확인한다. 상업용 에셋에는 에이전트가 `--commercial` 필터를 사용한다.
4. 구조화된 명세와 브리프가 필요할 때 에이전트는 [build-generation-brief](skills/build-generation-brief/SKILL.md)를 따른다. 새 설계는 에이전트가 직접 작성해 `--design`으로 전달하고 수치 변형은 기준 명세를 보존한 채 `--base`로 만든다. 실행 증거가 없으면 에이전트는 채택·기각을 보류한다.
5. 에이전트는 원본 갱신 후 `tools/review.py check`를 실행한다. 원문과 분석을 대조한 선택 ID만 `record`하고, 삭제한 기존 검토 ID는 이유와 함께 `retire`한다. 재수집만으로 분석을 재승인하지 않는다.
6. 에이전트는 `tools/library.py validate --originals`와 관련 테스트로 변경을 검증한다. `_intake`는 검수 대기 영역이며 검색·제작·백업의 근거로 사용하지 않는다. 워크트리 정리 전 외부 로컬 백업과 복원 근거를 확인한다.

명령은 `game-knowledge/` 안에서 `uv run python tools/<도구>.py`로 실행한다. 원본을 직접 수정하거나 외부 서비스에 전송하지 않는다. 도구의 검색·계약 검증은 실제 게임 플레이와 감각 평가를 대신하지 않는다.
