# Principles

Aim for the state where **nothing is left to remove**. Put effort where the current task needs it, and return to a problem when it shows up.

- Keep changes scoped to the current issue; avoid speculative abstractions, layers, or error handling beyond what the task needs.
- Before running final checks, reread the diff and delete every line the change runs without.
- Documents (ADRs, issues, GLOSSARY) and code comments carry the decision and the reason it was chosen. Add uses, examples, or background only when asked; reread and delete sentences the decision stands without.
- When the user directs work ahead of need (a refactor, a common layer), stay within that choice as small as it allows.

# Repo pointers

- Issues: Linear team `X2` via the Linear MCP tools. See `docs/agents/issue-tracker.md`.
- Triage labels: see `docs/agents/triage-labels.md`.
- Domain docs: root `GLOSSARY.md` + `docs/adr/`. See `docs/agents/domain.md`.
- Human-facing docs (`README.md`, `docs/benchmarks/README.md`, `docs/specs/**/README.md`): see `docs/agents/human-docs.md`.
- Running, building, deploying, observing: follow the matching guide in the `README.md` task table (`작업별 문서`).
