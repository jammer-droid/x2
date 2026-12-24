# Issue tracker: Linear

Linear 팀 `X2`는 작업 범위와 진행 상태를 관리한다. 시스템 동작과 결정의 원본은 [저장소 스펙](../specs/README.md)이다. 에이전트는 이슈를 다룰 때만 Linear MCP를 사용한다.

## Conventions

- **이슈 만들기**: `save_issue`에 `team: "X2"`, `title`, `description`. 할 일 후보는 `state: "Backlog"`로 만든다. 본문에는 기능과 연관 문서(있을 때만)를 적는다.
- **이슈 읽기**: `get_issue`(본문). 토론은 `list_comments`로 따로 읽는다.
- **이슈 목록**: `list_issues`에 `team: "X2"`와 `state`·`label`·`query` 필터. `hasNextPage`가 true면 cursor로 다음 페이지를 읽는다.
- **sub-issue**: `save_issue`의 `parentId`에 부모 ID(예: `X2-3`).
- **댓글**: `save_comment`에 `issueId`, `body`.
- **라벨 붙이기/떼기**: `save_issue`의 `addLabels` / `removeLabels`. `labels`는 전체를 바꾸므로 쓰지 않는다.
- **닫기**: 목표 달성 근거를 `save_comment`로 남기고 `state: "Done"`으로 옮긴다. 사용자가 목표를 더 이상 추구하지 않기로 결정하면 이유와 확보한 근거를 남기고 `"Canceled"`로 옮긴다.

## 작업과 이슈

- 부모 이슈(단일 작업은 해당 이슈)에 목표·범위·완료 기준과 관련 스펙의 경로를 둔다. 변경안은 작업 브랜치도 명시한다. 착수 전 후보에는 브랜치를 만들지 않는다.
- 하위 이슈(`parentId`)에는 해당 단계의 결과와 확인 기준만 두고 순서는 `blockedBy`로 묶는다. 댓글은 토론과 검증 근거에 쓴다.
- 단독 하위 이슈도 부모의 범위와 관련 합의를 확인하고 [스펙](domain.md)을 구현자와 리뷰어에게 전달한다. 이전 이슈에만 남은 조건은 누락하지 말고 스펙 변경에 반영한다. 서로 어긋나는 합의는 구현 전에 해소한다.
- 작업을 시작하면 부모를, 단계를 시작하면 하위 이슈를 `In Progress`로 옮긴다. 단계가 끝나면 확인 출력과 만들면서 정한 값(포트 등)을 하위 이슈에 댓글로 남기고 `Done`으로 옮긴다.
- 부모 이슈의 `Done` 기준은 하위 이슈의 완료가 아니라 전체 목표 달성이다. 실험으로 가설을 기각했다면 실험은 완료하되 개선 목표는 별도로 판정한다.
- 목표 달성에 필요한 작업과 검증은 부모 이슈에 남긴다. 독립적인 개선은 구체적인 필요가 있을 때만 별도 `Backlog` 이슈로 관리한다.
- 커밋 본문에 magic word와 이슈 ID를 넣으면 GitHub webhook이 커밋을 이슈에 붙인다. 단계 커밋은 하위 이슈에 `Part of X2-n`, 상태를 건드리지 않는 참조는 `Related to X2-n`을 쓴다. `Fixes X2-n`은 push 시 부모가 `Done`으로 바뀌므로 목표 달성 근거를 남긴 뒤에만 쓴다. ID만 쓰면 붙지 않는다.

## When a skill says "publish to the issue tracker"

X2 팀에 Linear 이슈를 만든다.

## When a skill says "fetch the relevant ticket"

`get_issue`와 `list_comments`로 읽는다.

## Wayfinding operations

Used by `/wayfinder`. The **map** is a single issue with **child** issues as tickets.

- **Map**: `wayfinder:map` 라벨이 붙은 이슈 하나. 본문에 Notes / Decisions-so-far / Fog.
- **Child ticket**: map의 sub-issue(`parentId`). 라벨 `wayfinder:<type>`(`research`/`prototype`/`grilling`/`task`).
- **Blocking**: Linear의 blocked-by 관계(`save_issue`의 `blockedBy`). 모든 blocker가 Done/Canceled면 풀린 것이다.
- **Frontier query**: map의 열린 child 중 열린 blocker도 assignee도 없는 것. map 순서상 첫 번째.
- **Claim**: `save_issue`에 `assignee: "me"`. 세션의 첫 쓰기.
- **Resolve**: 답을 댓글로 남기고 `Done`으로 옮긴 뒤, map의 Decisions-so-far에 요지와 링크를 덧붙인다.
