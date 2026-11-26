# Principles

Aim for the state where **nothing is left to remove**. Before adding, ask whether something can be removed.

- Build bottom-up: start from the smallest server that runs, reach the core feature first, add the rest after.
- Write only the code the current step needs to run. Add a dependency, trait, generic, module or crate split, config option, error type, or logging when the running code actually hurts without it.
- After proposing code, reread it and delete every line the step still runs without.

## Language

- Respond in the language the user writes in.

## Agent skills

### Domain docs

Single-context: root `GLOSSARY.md` + `docs/adr/`. See `docs/agents/domain.md`.
