# 게임 개발 지식 라이브러리

[주제별 학습](knowledge/README.md)에서 문제에 맞는 개념을 읽고, [원문별 분석](knowledge/references/README.md)과 [로컬 원본 목차](LOCAL-INDEX.md)에서 근거를 확인한다. [에셋 카탈로그](references/assets.md)는 용도와 형식을, [이용 조건](references/rights.md)은 사용할 수 있는 범위를 설명한다. 에셋 파일은 내려받지 않았다.

```mermaid
flowchart LR
    A[질문과 학습] --> B[검색과 원문 대조]
    B --> C[행동과 상호작용 설계]
    C -. 명세가 필요할 때 .-> D[CLI 검증과 제작 브리프]
    D -. 후속 실험 .-> E[실행 증거와 판단 기록]
```

## 자료 찾기

아래 명령은 저장소의 `game-knowledge/` 안에서 실행한다. `uv run`은 `pyproject.toml`과 잠금 파일의 Python 환경을 준비한다. 검색 도구는 PDF 본문 추출에 `pdftotext`를 사용한다. 검증기는 로컬 PDF를 수치 근거로 지정했을 때 `pdfinfo`로 페이지 번호(`p.6` 등)가 문서 범위 안인지 확인한다. 첫 검색은 로컬 인덱스를 만들며 이후 자료 변경을 감지해 재생성한다.

```sh
cd game-knowledge
uv run python tools/search.py search '공격이 가볍다'
uv run python tools/search.py search '2D 파티클' --commercial
uv run python tools/search.py get_concept hitstop
uv run python tools/search.py get_related hitstop
uv run python tools/search.py find_references hitstop
uv run python tools/search.py status
```

검색 결과는 ID·요약·근거·경로·PDF 페이지를 반환한다. 상업용 검색은 제작 입력과 상업 사용이 모두 허용된 에셋을 반환한다. 기본 개념 조회는 간결한 메타데이터와 요약을 제공하며 자세한 학습에는 결과의 Markdown 경로를 연다. 검색 인덱스는 `.cache/`의 파생 자료이며 원본 문서가 기준이다.

## 명세와 실험

사용자는 원하는 플레이를 자연어로 설명한다. 프로젝트 에이전트는 [design-mechanic](skills/design-mechanic/SKILL.md)으로 요청을 행동과 상호작용으로 나누고 원문에서 확인한 사례와 실험 제안을 구분한다. 메커닉 학습, 목표 정의, 프로토타입 제작에는 설계 파일이 필수가 아니다.

구조화된 명세와 제작 브리프가 필요하면 에이전트는 [행동 조합 설계](schemas/composed-design.md)를 직접 작성하고 [build-generation-brief](skills/build-generation-brief/SKILL.md)를 따른다. 에이전트는 근거가 부족한 부분을 밝히고 필수 조건을 정할 수 없으면 명세 저장을 보류한다.

`tools/brief.py --design PATH`는 에이전트가 작성한 YAML 또는 JSON을 읽는다. CLI는 검증한 명세(`specification`), 다섯 부분의 제작 브리프(`brief`), 선택한 근거(`evidence`)와 검색 후보(`search_matches`)를 JSON으로 출력한다. `--spec-out`은 명세만 새 파일에 저장한다. 요청 원문도 인자로 주면 `design.request`와 정확히 일치해야 한다. 설계 없이 자연어만 받는 경로는 기존의 단순 점프 또는 대시·근접 공격 실험과의 호환용이다.

아래 명령은 [설계 입력 예시](schemas/designs/aerial-cut.yaml)로 생성과 수치 변형을 확인한다. 새로 체크아웃한 작업자는 Git에 없는 원본을 [백업에서 복원](#보관과-복원)하거나 `uv run python tools/library.py collect ex-walking-06 saltmire-hitbox saltmire-license`로 예시에 필요한 코드와 고지를 먼저 수집한다.

```sh
work=$(mktemp -d)
uv run python tools/brief.py --design schemas/designs/aerial-cut.yaml --spec-out "$work/base.json"
uv run python tools/library.py validate-spec "$work/base.json"
uv run python tools/brief.py --base "$work/base.json" --preserve '도약 궤적과 착지 취소 규칙' \
  --change '공격 준비 시간을 줄여 첫 접촉 시점을 비교한다' --parameters '{"startup":1}' \
  --spec-out "$work/candidate.json"
uv run python tools/library.py validate-spec "$work/candidate.json"
```

변형은 기준 명세의 기존 파라미터만 조정한다. 위의 `startup` 1 tick은 실험 제안이다. 검증기는 [문서 규격](schemas/README.md)에 따라 구조·참조·권한과 설계에서 생성한 필드의 일치를 검사한다. 독립 검토자는 의도와 원문 근거의 일치를 확인한다. CLI는 씬을 제작하거나 실행하지 않는다.

후속 실험에서 에이전트는 `experiments/`에 고정 조건·관측·결과 파일·판단 이유를 기록한다. 실행 증거가 없으면 에이전트는 [판단을 보류한다](schemas/examples/experiment-deferred.yaml). `uv run python tools/library.py validate`는 문서와 실험 계약을 함께 검사한다.

에이전트는 다음 프로젝트 Skill을 사용한다.

| 작업 | 절차 |
| --- | --- |
| 원문 관찰과 해석 분리 | [analyze-game-reference](skills/analyze-game-reference/SKILL.md) |
| 입력·상태·파라미터 설계 | [design-mechanic](skills/design-mechanic/SKILL.md) |
| 2D·3D 표현과 에셋 선택 | [define-art-direction](skills/define-art-direction/SKILL.md) |
| 제작 준비와 명세 출력 | [build-generation-brief](skills/build-generation-brief/SKILL.md) |
| 실험 비교와 판단 | [evaluate-prototype](skills/evaluate-prototype/SKILL.md) |

## 원본 갱신과 재검토

원본은 `originals/`에 별도로 보존한다. 카탈로그의 문서별 권한을 확인한 항목만 수집하며 원본 파일과 receipt의 URL·해시·수집 시각을 연결한다. 개별 갱신은 지정한 문서를 다시 받고, 재개 명령은 이미 검증된 원본을 유지한다. 재개 명령에는 `--source game-ai-pro`처럼 출처를 지정할 수 있다.

```sh
uv run python tools/library.py collect ex-walking-01
uv run python tools/collect_all.py --source game-mechanic-explorer
uv run python tools/library.py validate --originals
uv run python tools/review.py check
```

`review.py check`가 가공 문서와 근거의 변경을 알리면 원문·조건·수치·이용 범위를 대조한다. 검토를 마친 ID에만 `record ID --reviewer '검토자' --note '비교한 범위와 결과'`를 실행한다. 검토 없이 모든 ID를 일괄 승인하지 않는다. `retire ID --reviewer '검토자' --note '제거 이유'`는 의도적으로 삭제한 기존 검토 ID를 기록하는 명령이며 현재 존재하는 자료를 숨기는 기능이 아니다.

## 보관과 복원

```sh
uv run python tools/archive.py backup
uv run python tools/archive.py restore '/백업/파일.zip' '/새/경로/game-knowledge'
```

백업 기본 위치는 `~/Library/Application Support/x2-game-knowledge/backups/`다. `--directory`로 워크트리 밖의 다른 위치를 지정할 수 있다. 백업은 원본을 옮기지 않고 검증된 원본·증명 파일·편집 문서·도구·잠금 파일을 새 ZIP으로 보존한다. 복원 대상은 아직 존재하지 않는 디렉터리여야 하며 복원 도구는 해시와 계약을 검증하고 원본 목차를 재생성한다.

수집 대기 폴더 `_intake`, `.venv`, 검색 인덱스와 캐시는 백업에 포함하지 않는다. 복원 데이터 자체는 네트워크 없이 검증할 수 있지만, 다른 컴퓨터의 Python 환경과 `uv` 의존성을 처음 준비할 때는 설치 파일이나 네트워크가 필요할 수 있다. 원본과 캐시는 Git에서 제외하며 로컬 백업의 보관도 자료별 이용 조건을 따른다.

## 확인한 한계

원본과 한국어 분석은 모두 같은 범위를 다루지는 않는다. 분석 문서에는 적용 범위와 근거 위치를 기록했다. 외부 글의 관측을 게임 실행으로 검증한 결과와 혼동하지 않는다. 대량 원본 중 가공되지 않은 자료는 원본 검색과 목차로 읽는다.

일부 PDF는 글꼴 때문에 텍스트 추출이 제한된다. macOS에서 `swiftc`를 사용할 수 있으면 로컬 Vision/PDFKit OCR로 보완하며 원본은 바꾸지 않는다. OCR은 검색을 돕는 추출 결과이므로 인용·숫자는 PDF와 대조한다. 다른 환경이나 도구가 없는 경우에는 검색 상태의 제한을 확인하고 PDF 뷰어로 읽는다. HTML의 상대 이미지·웹사이트 루트 링크·JavaScript 상호작용 전체는 오프라인으로 재현되지 않는다. Godot 문서의 본문은 주변 내비게이션과 분리해 검색한다. 검색 결과의 문자 위치는 추출한 텍스트 기준이며 원본 HTML 행 번호와 다르다.
