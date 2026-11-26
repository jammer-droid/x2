# Workflow

## `/implement`

Once per clone, run `git config core.hooksPath .githooks`; the pre-commit hook runs fmt, clippy, tests, and `cargo machete`.

Before the first commit, branch from `main` as `<issue>-<slug>`. Put `Closes #<issue>` in the PR body, never in a commit message.

Commit the implementation first, then review that commit. Commit review fixes separately.

## `/code-review`

Inputs:

- Fixed point: if the user gives none, use the commit just before the work started.
- Standards sources: `CODING_STANDARDS.md` and `GLOSSARY.md`.
- Give reviewers only the diff, the spec, and the standards.

After the skill finishes, before changing any code, hand the user its aggregate (`## Standards`, `## Spec`, one-line summary) followed by a resolution table. The user decides each resolution. A finding kept by user decision: update the standards source it contradicts in the same commit.

| Axis | Finding | Resolution |
|---|---|---|
| Spec | <one line> | Fixed `<sha>` / Kept: <reason> |

Write "No findings" for an axis with none.

## `/pr`

End the PR body with a `## Code review` section holding the review report's summary and resolution table. With no findings, write "No findings". Tick the issue's acceptance criteria in the PR body as a checklist.
