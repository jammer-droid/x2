# Workflow

## `/implement`

Commit the implementation first, then review that commit. Commit review fixes separately.

## `/code-review`

Inputs:

- Fixed point: if the user gives none, use the commit just before the work started.
- Standards sources: the "공통 규칙", "프레임워크 방침", "진행 원칙", and "외부 crate" sections of `docs/plans/plan.md`, plus `GLOSSARY.md` and `docs/agents/domain.md`.
- Give reviewers only the diff, the spec, and the standards.

After the skill finishes, before changing any code, hand the user its aggregate (`## Standards`, `## Spec`, one-line summary) followed by a resolution table. The user decides each resolution.

| Axis | Finding | Resolution |
|---|---|---|
| Spec | <one line> | Fixed `<sha>` / Kept: <reason> |

Write "No findings" for an axis with none.

## `/pr`

End the PR body with a `## Code review` section holding the review report's summary and resolution table. With no findings, write "No findings".
