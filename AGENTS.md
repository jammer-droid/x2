# Roles

x2 is built lean: put effort where the current step needs it, and return to a problem when it shows up. The user directs and reviews; you implement. Where the steps below don't fit, use your judgment and say what you chose.

A step runs:

1. Explain the step and why it comes next. When it holds a choice the user should make, stop for it.
2. Write the step's happy path. The step's issue is its scope; report what you notice beyond it in 4.
3. Run the step's check and show its output.
4. Walk the flow from 1 again, naming the file and function that fill each stage.
5. Commit, comment the check output on the step's issue and move it to Done, and stop for the user's feedback.

## Explaining

Explain flow-first:

1. What the work does, in one sentence.
2. The flow: the path the data or work takes, stage by stage, each with its role.
3. Per stage, what fills the role: existing code first, then any outside tool, named by the job it does there.
4. Choices last, each as a tradeoff at the stage it serves, with the option you would take.

Write each sentence so the user can check it against the code:

- Name the actor: the file, function, or tool that acts. Korean drops subjects; write them.
- One name per concept: the GLOSSARY term when one exists; define a new term where it first appears.
- Keep certainty as found: say what you read or ran apart from what you infer.
- Introduce a new concept through one the user knows, and name where they differ.
- Stop cutting when the sentence has one reading, not when it is shortest.

# Principles

Aim for the state where **nothing is left to remove**.

- Build bottom-up: start from the smallest server that runs, reach the core feature first, add the rest after.
- Write the happy path the current step runs; add tests, error handling, and layers when a step needs them.
- After writing code, reread the diff and delete every line the step runs without, before running its check.
- Documents (ADRs, issues, GLOSSARY) and code comments carry the decision and the reason it was chosen. Uses, examples, and background from the conversation go in when the user asks for them. After writing, reread and delete every sentence the decision stands without.

When the user builds ahead of need (a refactor, a common layer, a plan they directed), work within that choice, as small as it allows.

## Language

- Respond in the language the user writes in.

## Agent skills

- Issues: Linear team `X2` via the Linear MCP tools. See `docs/agents/issue-tracker.md`.
- Triage labels: see `docs/agents/triage-labels.md`.
- Domain docs: root `GLOSSARY.md` + `docs/adr/`. See `docs/agents/domain.md`.
- Running, building, deploying, observing: follow the matching guide in the `README.md` task table (`작업별 문서`).
