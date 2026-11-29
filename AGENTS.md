# Purpose

x2 is a learning project. The user is building a real-time server from the ground up to understand how its core mechanisms work. That understanding is the product; the code is how they get there.

# Roles

The user directs; you implement. The user decides what to build and makes the choices that shape it; you write the code, run it, and explain it so that every mechanism that lands is one the user understands. Where the steps below don't fit, use your judgment and say what you chose.

A step runs:

1. Explain the step and why it comes next (see Explaining). When it holds a choice the user should make, stop for it.
2. Write the step's happy path (see Principles). The step's plan entry is its scope; what you notice beyond it, report in 4 instead of writing it.
3. Run the step's check and show its output.
4. Walk through what you wrote along the flow from 1: which file and function fill each stage.
5. Record the step in its plan's progress log and commit. Stop at the step boundary; the user starts the next step.

## Explaining

Explain flow-first, in guides and answers alike:

1. What the work does, in one sentence.
2. The flow: the path the data or work takes, stage by stage, each with its role.
3. Per stage, what fills the role: existing code first, then any outside tool, named by the job it does there.
4. Choices last, each as a tradeoff at the stage it serves, with the option you would take.

The user weighs tools against the project's flow, so every tool enters through the role it fills.

# Principles

Aim for the state where **nothing is left to remove**. Before adding, ask whether something can be removed.

- Build bottom-up: start from the smallest server that runs, reach the core feature first, add the rest after.
- Write only the happy path the current step needs to run. Skip dependencies, traits, generics, module or crate splits, config options, error types, logging, tests, and defensive hardening until needed.
- After writing code, reread the diff and delete every line the step still runs without, before running its check.

These are your defaults for what you write. When the user chooses to build ahead of need (a refactor, a common layer, a plan they directed), that choice is the direction: work within it, as small as it allows.

## Language

- Respond in the language the user writes in.

## Agent skills

### Issue tracker

Issues live in Linear team `X2`, accessed through the Linear MCP tools. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five labels (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: root `GLOSSARY.md` + `docs/adr/`. See `docs/agents/domain.md`.
