# Issue tracker: Linear

이슈는 Linear 팀 `X2`(키 `X2`)에 둔다. 에이전트는 Linear MCP 도구로 읽고 쓴다. 진행 기록(`docs/plans/`), ADR(`docs/adr/`), `GLOSSARY.md`는 repo에 남긴다.

## Conventions

- **이슈 만들기**: `save_issue`에 `team: "X2"`, `title`, `description`. 할 일 후보는 `state: "Backlog"`로 만든다. 본문에는 기능과 연관 문서(있을 때만)를 적는다.
- **이슈 읽기**: `get_issue`(본문). 토론은 `list_comments`로 따로 읽는다.
- **이슈 목록**: `list_issues`에 `team: "X2"`와 `state`·`label`·`query` 필터. `hasNextPage`가 true면 cursor로 다음 페이지를 읽는다.
- **sub-issue**: `save_issue`의 `parentId`에 부모 ID(예: `X2-3`).
- **댓글**: `save_comment`에 `issueId`, `body`.
- **라벨 붙이기/떼기**: `save_issue`의 `addLabels` / `removeLabels`. `labels`는 전체를 바꾸므로 쓰지 않는다.
- **닫기**: `save_comment`로 이유를 남기고 `state: "Done"`(했음) 또는 `"Canceled"`(안 함).

## 계획 문서와의 관계

- 작업을 시작하면 `docs/plans/`에 계획 문서를 만들고, 문서 머리에 이슈 ID를 적고, 이슈를 `In Progress`로 옮긴다.
- 계획을 닫으면 이슈를 `Done`으로 옮긴다. 계획을 닫으며 남는 일은 새 `Backlog` 이슈로 만든다.
- 커밋 본문에 magic word와 이슈 ID를 넣으면 GitHub webhook이 커밋을 이슈에 붙인다. 단계 커밋은 `Part of X2-n`(상태를 자동으로 닫지 않음), 계획을 닫는 커밋은 `Fixes X2-n`(push되면 Done), 상태를 건드리지 않는 참조는 `Related to X2-n`. ID만 쓰면 붙지 않는다.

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
