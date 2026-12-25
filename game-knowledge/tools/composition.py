"""Checks and a deterministic Specification projection for composed actions."""

import re
import subprocess
from graphlib import CycleError, TopologicalSorter
from itertools import combinations
from pathlib import Path


def describe_states(states):
    return (
        ", ".join(f"{key}={value}" for key, value in sorted(states.items())) or "유지"
    )


def parameter_description(parameter):
    origin = parameter.provenance
    if origin.kind == "source":
        return f"원문 {origin.source_id} {origin.locator}"
    return f"실험 제안 · {origin.rationale}"


POLICIES = {
    "concurrent": "두 행동은 각자 진행하고 다른 행동의 유지 상태를 보존한다.",
    "exclusive": (
        "동시 시작 후보 중 우선순위가 큰 행동이 시작한다. 진행 중이면 새 요청을 거부한다. "
        "취소가 완료된 뒤에 새 입력으로 다시 시도한다."
    ),
    "after": (
        "앞 행동의 정상 종료마다 뒤 행동의 새 입력과 발동을 한 번만 허용한다. "
        "취소는 인정하지 않고 자동으로 시작하지 않는다."
    ),
}


def project_design(design):
    rules = [
        (
            f"공통 시간 기준 {design.tick_rate_hz} Hz. 판정기는 행동 시작 기준 [시작, 종료) tick에만 "
            "사건을 검사하고 종료·취소 tick부터 새 사건을 버린다."
        )
    ]
    refs = []
    for action in design.actions:
        refs.extend(action.concepts)
        refs.extend(action.sources or [])
        state = action.states
        rules.append(
            f"{action.id} ({action.actor}) · 입력 {action.input}, 발동 {action.start or action.input}, "
            f"기간 {action.duration} tick, 종료 {action.end or '기간 만료'}, 우선순위 {action.priority}. "
            f"진입 {describe_states(state.entry)} → 진행 {describe_states(state.running)} "
            f"→ 복귀 {describe_states(state.finish)}. "
            + (
                f"취소 {action.cancel} → {describe_states(state.cancel)}. "
                if action.cancel
                else ""
            )
            + (
                f"파라미터 {', '.join(action.parameters)}. "
                if action.parameters
                else ""
            )
            + f"근거 {', '.join(action.concepts)}."
        )
        for event in action.events:
            start, end = event.window
            rules.append(
                f"{action.id} · {event.id} [{start}, {end}) tick · {event.description}"
            )
    for pair in design.interactions:
        rules.append(
            f"{pair.id} · {' → '.join(pair.actions)} ({pair.policy}) · "
            f"{POLICIES[pair.policy]} {pair.description}"
        )
    acceptance = []
    for measurement in design.measurements:
        obs = measurement.observe
        targets = ", ".join([*obs.events, *obs.states, *obs.parameters])
        acceptance.append(
            f"{measurement.scenario} · 관측 {targets} · {measurement.expected}"
        )
    return {
        "gameplay": {
            "core_loop": [f"{i.text} ({', '.join(i.targets)})" for i in design.intents],
            "inputs": [
                f"{key} · {value}" for key, value in sorted(design.signals.items())
            ],
            "states": [
                f"{name}.{axis} · {', '.join(values)} · 초기 {actor.initial[axis]}"
                for name, actor in sorted(design.actors.items())
                for axis, values in sorted(actor.states.items())
            ],
            "rules": rules,
            "parameters": [
                {
                    "id": p.id,
                    "value": p.value,
                    "unit": p.unit,
                    "description": parameter_description(p),
                }
                for p in design.parameters
            ],
        },
        "knowledge_refs": list(dict.fromkeys(refs)),
        "acceptance": acceptance,
    }


def unique(values, label):
    seen = set()
    for value in values:
        if value in seen:
            raise ValueError(f"duplicate {label}: {value}")
        seen.add(value)
    return seen


def require_known(values, choices, label):
    for value in unique(values, label):
        if value not in choices:
            raise ValueError(f"unknown {label}: {value}")


def check_intents(design):
    unique((intent.id for intent in design.intents), "intent")
    actions = {a.id for a in design.actions}
    pairs = {p.id: p.actions for p in design.interactions}
    targets = unique(
        (item.id for item in [*design.actions, *design.interactions]), "target"
    )
    covered = set()
    for intent in design.intents:
        require_known(intent.targets, targets, "intent target")
        for target in intent.targets:
            covered.update(pairs.get(target, [target]))
    if missing := actions - covered:
        raise ValueError(f"no intent targets actions: {sorted(missing)}")
    for item in design.unresolved:
        if item.critical:
            raise ValueError(f"critical unresolved question: {item.question}")
        if not (item.intents or item.actions or item.tools):
            raise ValueError(
                "unresolved question must identify affected intents, actions or tools"
            )
        require_known(item.intents, {i.id for i in design.intents}, "unresolved intent")
        require_known(item.actions, actions, "unresolved action")


def check_state(actor, states, label):
    for axis, value in states.items():
        if value not in actor.states.get(axis, []):
            raise ValueError(f"{label}: undeclared state {axis}={value}")


def action_parameters(action):
    times = [action.duration, *(t for event in action.events for t in event.window)]
    return set(action.parameters) | {t for t in times if isinstance(t, str)}


def check_timing(action, parameters):
    def tick(value):
        if isinstance(value, int):
            return value
        if value not in parameters or parameters[value].unit != "tick":
            raise ValueError(f"{action.id}: unknown or non-tick parameter {value}")
        return parameters[value].value

    duration = tick(action.duration)
    if duration <= 0:
        raise ValueError(f"{action.id}: duration must be positive")
    for event in action.events:
        start, end = map(tick, event.window)
        if not 0 <= start < end <= duration:
            raise ValueError(
                f"{event.id}: invalid tick window [{start}, {end}) for duration {duration}"
            )


def check_design(design):
    check_intents(design)
    for name, actor in design.actors.items():
        if actor.initial.keys() != actor.states.keys():
            raise ValueError(f"{name}: initial must cover all state axes")
        check_state(actor, actor.initial, f"{name}.initial")
        for axis, values in actor.states.items():
            unique(values, f"{name}.{axis} state")

    events = unique((e.id for a in design.actions for e in a.events), "event")
    unique((p.id for p in design.parameters), "parameter")
    parameters = {p.id: p for p in design.parameters}
    observed_states = set()
    used_parameters = set()
    for action in design.actions:
        if action.actor not in design.actors:
            raise ValueError(f"{action.id}: unknown actor {action.actor}")
        for signal in (action.input, action.start, action.end, action.cancel):
            if signal is not None and signal not in design.signals:
                raise ValueError(f"{action.id}: unknown signal {signal}")
        if action.cancel and action.cancel == action.end:
            raise ValueError(f"{action.id}: cancel and end require distinct signals")
        if (action.cancel is None) != (action.states.cancel is None):
            raise ValueError(f"{action.id}: cancel requires both signal and state")
        for phase, states in action.states:
            if states is not None:
                check_state(design.actors[action.actor], states, f"{action.id}.{phase}")
                observed_states.update(f"{action.actor}.{axis}" for axis in states)
        check_timing(action, parameters)
        require_known(action.parameters, parameters, "action parameter")
        used_parameters.update(action_parameters(action))
        unique(action.concepts, "concept")
        unique(action.sources or [], "source")

    check_interactions(design)
    for measurement in design.measurements:
        obs = measurement.observe
        if not (obs.events or obs.states or obs.parameters):
            raise ValueError("measurement must observe an event, state or parameter")
        require_known(obs.events, events, "observed event")
        require_known(obs.states, observed_states, "observed state")
        require_known(obs.parameters, used_parameters, "observed parameter")


def compatible(left, right, pair):
    for axis, value in left.items():
        if axis in right and value != right[axis]:
            raise ValueError(f"{pair.policy} {pair.id}: conflicting state on {axis}")


def check_interactions(design):
    actions = {a.id: a for a in design.actions}
    policies = {}
    predecessors = {key: set() for key in actions}
    for pair in design.interactions:
        require_known(pair.actions, actions, "interaction action")
        key = frozenset(pair.actions)
        if key in policies:
            raise ValueError(f"duplicate action pair: {pair.actions}")
        policies[key] = pair.policy
        first, second = (actions[name] for name in pair.actions)
        if pair.policy == "exclusive" and first.priority == second.priority:
            raise ValueError(f"{pair.id}: exclusive priority tie")
        if pair.policy == "after":
            predecessors[second.id].add(first.id)
            if first.actor == second.actor:
                compatible(
                    first.states.running | first.states.finish,
                    second.states.entry,
                    pair,
                )
        if pair.policy == "concurrent" and first.actor == second.actor:
            for a, b in ((first, second), (second, first)):
                for state in (a.states.running, a.states.finish, a.states.cancel or {}):
                    compatible(state, b.states.running, pair)
    for a, b in combinations(design.actions, 2):
        if a.actor == b.actor and frozenset((a.id, b.id)) not in policies:
            raise ValueError(f"missing policy for {a.id}, {b.id}")
    try:
        TopologicalSorter(predecessors).prepare()
    except CycleError as error:
        raise ValueError(f"after cycle: {error.args[1]}") from error
    check_entry_states(design, policies, predecessors)


def check_entry_states(design, policies, predecessors):
    # Track possible values per axis. External signal timing and joint reachability stay unproven.
    possible = {
        a.id: set(design.actors[a.actor].initial.items()) for a in design.actions
    }
    reached = set()
    while len(reached) < len(design.actions):
        before = len(reached)
        for a in design.actions:
            if a.id in reached or not predecessors[a.id] <= reached:
                continue
            if not a.states.entry.items() <= possible[a.id]:
                continue
            reached.add(a.id)
            for b in design.actions:
                if a.actor != b.actor or b.id in reached:
                    continue
                possible[b.id].update((a.states.running | a.states.finish).items())
                if a.states.cancel is not None:
                    possible[b.id].update((a.states.running | a.states.cancel).items())
                if policies[frozenset((a.id, b.id))] == "concurrent":
                    possible[b.id].update(a.states.running.items())
        if len(reached) == before:
            raise ValueError(
                f"unreachable actions: {sorted(possible.keys() - reached)}"
            )


def matches_location(origin, reference):
    path = Path(reference["path"])
    if path.suffix == ".md" and reference["locator"] != path.name:
        locations = reference["locator"]
        return origin.locator == locations or origin.locator in (
            part.strip() for part in locations.split(";")
        )
    if path.suffix.lower() == ".pdf":
        page = re.fullmatch(r"p\.([1-9][0-9]*)", origin.locator)
        if not page:
            return False
        try:
            result = subprocess.run(
                ["pdfinfo", str(path)], capture_output=True, check=True, timeout=10
            )
        except (OSError, subprocess.SubprocessError) as error:
            raise ValueError(f"pdfinfo could not verify {origin.source_id}") from error
        pages = re.search(rb"^Pages:\s+(\d+)\s*$", result.stdout, re.MULTILINE)
        return pages is not None and int(page[1]) <= int(pages[1])
    try:
        text = path.read_text()
    except UnicodeDecodeError:
        return False
    lines = re.fullmatch(r"L([1-9]\d*)(?:-L([1-9]\d*))?", origin.locator)
    if lines:
        start, end = lines.groups()
        return int(start) <= int(end or start) <= len(text.splitlines())
    return origin.locator in text


def check_parameter_sources(design, evidence, documents):
    uses = {a.id: action_parameters(a) for a in design.actions}
    for p in design.parameters:
        selected = [item for item in evidence if p.id in uses[item["action"]]]
        if link := p.concept_parameter:
            selected = [item for item in selected if item["concept"] == link.concept]
            if not selected:
                raise ValueError(f"{p.id}: unlinked concept {link.concept}")
            params = documents[link.concept]["metadata"]["parameters"]
            units = {entry["id"]: entry["unit"] for entry in params}
            if link.parameter not in units:
                raise ValueError(f"{p.id}: unknown Concept parameter {link.parameter}")
            if p.unit != units[link.parameter]:
                raise ValueError(
                    f"{p.id}: unit differs from {link.concept}.{link.parameter}"
                )
        origin = p.provenance
        if origin.kind == "source":
            refs = [
                r
                for item in selected
                for r in item["references"]
                if r["id"] == origin.source_id
            ]
            if not refs:
                raise ValueError(f"{p.id}: unlinked source {origin.source_id}")
            if not any(matches_location(origin, ref) for ref in refs):
                raise ValueError(f"{p.id}: invalid source locator {origin.locator}")
