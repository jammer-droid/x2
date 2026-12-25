#!/usr/bin/env python3
"""Build a validated local experiment brief without running gameplay."""

import argparse
import copy
import hashlib
import json
import math
import re
import shutil
import sys
from pathlib import Path

import contracts
from contracts import read_mapping, validate_spec
from library import ROOT, load_catalog, unique_json_pairs
from search import search, get_concept, find_references


def capabilities():
    result = [
        {
            "tool": "python",
            "available": True,
            "required": True,
            "evidence": sys.executable,
        }
    ]
    for tool in ("godot", "ffmpeg", "blender"):
        executable = shutil.which(tool)
        result.append(
            {
                "tool": tool,
                "available": bool(executable),
                "required": False,
                "evidence": executable or "PATH에서 발견되지 않음",
            }
        )
    unity = next(
        iter(
            sorted(
                Path("/Applications/Unity/Hub/Editor").glob(
                    "*/Unity.app/Contents/MacOS/Unity"
                )
            )
        ),
        None,
    )
    result.append(
        {
            "tool": "unity",
            "available": unity is not None,
            "required": False,
            "evidence": str(unity) if unity else "표준 설치 경로에서 발견되지 않음",
        }
    )
    return result


def parameter(ident, unit, description, value):
    return {
        "id": ident,
        "unit": unit,
        "description": description + " · 실험 초기값이며 원문 권장값이 아님",
        "value": value,
    }


def legacy_experiment(query, root, base):
    # Match the whole request after removing only the two legacy flows' presentation qualifiers.
    text = re.sub(r"[\s,.!?]+", " ", query.casefold()).strip()
    text = re.sub(r" (?:아직 )?2d와 3d는 (?:미정|결정하지 않았다)$", "", text)
    text = re.sub(r" (?:[23]d )?(?:액션 )?게임(?:을 만들고 싶다)?$", "", text)
    text = re.sub(r"^[23]d ", "", text)
    if re.fullmatch(
        r"점프(?: 조작감|(?:가 답답하다)? (?:착지 직전 )?입력(?: 버퍼)?"
        r"(?:(?:을|를)? (?:기억|조절)(?:한다|해 ?줘)?)?)?"
        r"|jump(?: responsiveness| input buffer)?|coyote time",
        text,
    ):
        return "jump"
    approach = r"(?:(?:빠르게 |대시로 )?접근(?:해|해서|하고|한 뒤)|대시(?:로)?) "
    attack = r"(?:적을 )?(?:강하게 )?(?:근접 )?공격"
    compare = r"(?:의)? (?:타격감|(?:접촉 )?자세 유지 시간)을(?: 줄여| 늘려)? 비교한다"
    if re.fullmatch(
        rf"(?:{approach}{attack}|근접 공격)(?:(?:을 )?하는|한다|{compare})?"
        r"|melee(?: attack| combat)?|dash (?:attack|melee)",
        text,
    ):
        return "melee"
    candidates = ", ".join(item["id"] for item in search(root, query, limit=6))
    hint = "기준 수치만 바꾸려면 요청문을 생략하고 --change에 변경 이유를 적으세요. " if base is not None else ""
    raise ValueError(
        "요청에 별도 설계가 필요합니다. design-mechanic Skill에서 의도와 근거를 "
        f"확인한 뒤 --design PATH로 전달하세요. {hint}검색 후보: {candidates or '없음'}"
    )


def build_generation_brief(
    query=None,
    root=ROOT,
    base=None,
    preserve=None,
    change=None,
    commercial=False,
    parameters=None,
    design=None,
):
    root = Path(root)
    if design is not None:
        if not isinstance(design, dict):
            raise ValueError("--design requires a YAML/JSON mapping")
        if any(v is not None for v in (base, preserve, change, parameters)):
            raise ValueError("--design cannot be combined with --base, --preserve, --change or --parameters")
        if design.get("base_prototype") is not None:
            raise ValueError("base_prototype requires --base with the original specification")
        return composed_brief(design, query, root, capabilities(), commercial)
    if parameters is not None:
        if not isinstance(parameters, dict):
            raise ValueError("--parameters requires a JSON object")
        for name, value in parameters.items():
            if type(value) not in (int, float) or (
                isinstance(value, float) and not math.isfinite(value)
            ):
                raise ValueError(f"--parameters: {name} must be a finite number")
    toolset = capabilities()
    if base is not None:
        errors = validate_spec(base, root)
        if errors:
            raise ValueError("invalid base specification: " + "; ".join(errors))
        if not preserve or not change or not parameters:
            raise ValueError(
                "--base requires --preserve, --change and explicit --parameters"
            )
        if commercial and not base.get("commercial_use", False):
            raise ValueError("--commercial conflicts with base commercial_use")
        parameters = changed_parameters(base, parameters)
        toolset = refresh_capabilities(base["capabilities"], toolset)
        if base.get("design") is not None:
            data = vary_design(base, preserve, change, parameters)
            return composed_brief(data, query, root, toolset, commercial)
    legacy_refs = {
        "jump": ["input-buffer", "coyote-time", "variable-jump", "fixed-timestep"],
        "melee": [
            "dash",
            "melee-attack",
            "hit-detection",
            "hitstop",
            "animation-cancel",
            "anticipation",
        ],
    }
    if base is not None and query is None:
        scope = base["id"].partition("-")[0]
        if legacy_refs.get(scope) != base["knowledge_refs"]:
            raise ValueError("--base does not identify a known legacy experiment")
        query = " ".join(change)
    else:
        if not isinstance(query, str) or not query.strip():
            raise ValueError("request is empty")
        query = query.strip()
        scope = legacy_experiment(query, root, base)
    lower = query.casefold()
    jump = scope == "jump"
    ids = legacy_refs[scope]
    notes = [get_concept(root, ident) for ident in ids]
    if any(n is None for n in notes):
        raise ValueError("required local concepts are missing")
    evidence = []
    for ident, note in zip(ids, notes):
        refs = find_references(root, ident)
        if not refs:
            raise ValueError(f"no source evidence for {ident}")
        evidence.append(
            {
                "concept": ident,
                "path": str(root / note["path"])
                if not Path(note["path"]).is_absolute()
                else note["path"],
                "references": refs,
            }
        )
    matches = search(root, query, limit=6)
    undecided = any(w in lower for w in ("미정", "결정하지", "undecided")) or (
        "2d" in lower and "3d" in lower
    )
    dimension = (
        "undecided"
        if undecided
        else "3d"
        if "3d" in lower
        else "2d"
        if "2d" in lower
        else "undecided"
    )
    spec = {
        "id": scope + "-draft",
        "type": "Specification",
        "base_prototype": None,
        "hypothesis": "착지 직전 입력의 예약과 발판 이탈 유예가 의도한 점프의 누락을 줄인다."
        if jump
        else "짧은 대시 접근과 접촉 순간의 피드백이 공격 결과의 인지를 개선한다.",
        "preserve": list(preserve or []),
        "change": list(change or [query]),
        "capabilities": toolset,
        "gameplay": {},
        "visual": {
            "dimension": dimension,
            "art_style": "기하 도형으로 규칙을 먼저 관찰",
            "camera": "2D 직교 또는 3D 고정 카메라 후보",
            "motion": "판정 시간과 표시 애니메이션을 별도 기록",
        },
        "constraints": [
            "수치는 첫 비교를 위한 실험 설정이며 플레이 검증 전에는 채택하지 않는다.",
            "원본 자료는 교육 근거로만 사용하고 코드·이미지 복제는 별도 generation_inputs 허용 항목만 사용한다.",
            "에셋 카탈로그 항목은 다운로드되어 있지 않다. 초기 재현은 직접 만든 기본 도형으로 구성한다.",
            "실제 Unity/Godot 씬 생성·실행·베이킹은 후속 구현 단계다.",
        ],
        "knowledge_refs": ids,
        "generation_inputs": [],
        "commercial_use": commercial,
        "acceptance": [],
    }
    if jump:
        spec["gameplay"] = {
            "core_loop": [
                "발판 접근",
                "점프 입력",
                "착지 또는 이탈 결과 기록",
                "동일 입력 재생",
            ],
            "inputs": ["좌우 이동", "점프 누름과 해제"],
            "states": ["grounded", "airborne", "jump-buffered"],
            "rules": [
                "점프 실행 지점에서 예약 입력을 한 번만 소비한다.",
                "접지 유예는 성공한 점프에서 소비하고 다음 접지까지 복구하지 않는다.",
                "입력 만료와 접지 검사 순서를 tick마다 동일하게 적용한다.",
            ],
            "parameters": [
                parameter("sim_step", "s", "고정 시뮬레이션 간격", 1 / 60),
                parameter("jump_speed", "world-unit/s", "점프 초기 위쪽 속도", 8.0),
                parameter("gravity", "world-unit/s²", "아래쪽 중력 크기", 24.0),
                parameter("move_speed", "world-unit/s", "수평 이동 속도", 4.0),
                parameter("input_buffer", "s", "착지 전 입력 유효 시간", 0.1),
                parameter("coyote_window", "s", "발판 이탈 뒤 점프 유예", 0.08),
            ],
        }
        replay = [
            "착지 1 tick 전 점프 입력을 기록한다.",
            "유효 시간 밖 입력과 발판 이탈 직후 입력을 각각 기록한다.",
            "동일 초기 상태와 입력을 두 번 재생하고 jump 이벤트 수를 비교한다.",
        ]
        spec["acceptance"] = [
            "예약 창 안의 입력은 실행 조건 충족 시 정확히 한 번 소비된다.",
            "만료 입력과 소비한 접지 유예는 추가 점프를 만들지 않는다.",
            "동일 입력 재생의 tick별 상태가 일치한다.",
        ]
    else:
        spec["gameplay"] = {
            "core_loop": [
                "적의 공격 예고 관찰",
                "대시 접근",
                "근접 공격",
                "피격 결과 및 회복 관찰",
                "동일 입력 재생",
            ],
            "inputs": ["이동 방향", "대시", "공격"],
            "states": ["idle", "dash", "startup", "active", "recovery"],
            "rules": [
                "공격 시작마다 새 attack_id를 부여한다.",
                "startup이 끝난 tick부터 active 종료 직전 tick까지만 피해 후보를 검사한다.",
                "한 공격은 대상 캐릭터별 한 번 피해를 준다. 여러 Hurtbox는 동일 대상 ID로 묶는다.",
                "취소는 현재 공격 도형과 예약 사건을 정리하고 과거 attack_id의 사건을 거부한다.",
                "hitstop은 표시 자세 유지로 시작하며 공유 월드 시간은 계속 진행한다.",
            ],
            "parameters": [
                parameter("sim_step", "s", "고정 시뮬레이션 간격", 1 / 60),
                parameter(
                    "dash_speed",
                    "world-unit/s",
                    "입력 평면의 정규화 방향 대시 속도",
                    10.0,
                ),
                parameter(
                    "attack_reach", "world-unit", "기준점에서 근접 판정 최대 거리", 1.5
                ),
                parameter("damage", "hp", "타격당 체력 감소, 표적 시작 체력 100", 10),
                parameter("dash_duration", "s", "대시 지속 시간", 0.16),
                parameter("startup", "tick", "공격 준비 길이", 6),
                parameter("active", "tick", "피해 판정 길이", 3),
                parameter("recovery", "tick", "공격 회복 길이", 12),
                parameter("pose_hold", "s", "접촉 표시 자세 유지", 0.05),
            ],
        }
        replay = [
            "적 1개와 벽을 동일 위치에 배치하고 대시→공격 입력을 기록한다.",
            "적 Hurtbox 두 개가 동시에 닿는 경우와 활성 종료 직후 접촉을 재현한다.",
            "회복 중 취소 후 과거 attack_id 사건을 전달한다.",
            "동일 입력에서 자세 유지 0초와 실험값을 비교한다.",
        ]
        spec["acceptance"] = [
            "활성 구간 밖에서 피해가 발생하지 않는다.",
            "다중 Hurtbox 접촉도 대상별 피해 횟수는 한 번이다.",
            "취소된 공격 ID의 늦은 사건이 피해를 만들지 않는다.",
            "같은 입력 재생의 tick별 피해·상태 이벤트가 일치한다.",
        ]
    if base is not None:
        if not set(ids[:2]).issubset(base["knowledge_refs"]):
            raise ValueError("variation must retain the base experiment family")
        spec = copy.deepcopy(base)
        spec.update(
            base_prototype=base["id"],
            preserve=list(preserve),
            change=list(change),
            capabilities=toolset,
        )
    parameters = parameters or {}
    supported = {p["id"]: p for p in spec["gameplay"]["parameters"]}
    for key, value in parameters.items():
        if key not in supported or not 0 <= value < 1000:
            raise ValueError(f"invalid parameter override: {key}")
        if (
            key
            in (
                "sim_step",
                "active",
                "dash_duration",
                "dash_speed",
                "attack_reach",
                "jump_speed",
                "gravity",
            )
            and value <= 0
        ):
            raise ValueError(f"{key} must be positive")
        if supported[key]["unit"] == "tick" and int(value) != value:
            raise ValueError("tick counts must be integers")
        supported[key]["value"] = value
    catalog = finalize_spec(spec, scope, root)
    readable = brief_sections(spec, query, catalog)
    readable["how"]["dimension_options"] = [
        "2d 직교 화면과 평면 판정",
        "3d 고정 카메라와 공간 판정",
    ]
    readable["bake"].update(
        method=(
            "빈 로컬 프로토타입에 발판과 캐릭터 기본 도형을 배치한다. 점프는 속도·중력 기반 궤적을 사용하고 접지·이탈·입력 예약 표시를 tick 경계에 맞춘다."
            if jump
            else "빈 로컬 프로토타입에 공격자·표적 기본 도형을 배치한다. 준비·활성·회복 포즈를 파라미터 tick 경계에 맞춰 만들고 접촉 효과는 실제 hit 사건에서만 재생한다."
        ),
    )
    readable["observe"].update(
        replay=replay,
        capture=("착지" if jump else "접촉")
        + " 0.5초 전부터 1초 후까지 tick 로그와 가능한 프레임 캡처를 수집한다. 도구 부재 시 캡처 미수행을 기록한다.",
        events=[
            "tick", "input", "state", "jump_id" if jump else "attack_id", "accepted/rejected 사유",
        ],
    )
    readable["judge"]["human"] = [
        "입력 의도가 결과에 반영되는가?",
        "착지 결과를 다음 행동 전에 읽을 수 있는가?"
        if jump
        else "공격 결과를 다음 행동 전에 읽을 수 있는가?",
    ]
    return {
        "specification": spec,
        "brief": readable,
        "evidence": evidence,
        "search_matches": matches,
    }


def changed_parameters(base, overrides):
    parameters = (base.get("design") or base["gameplay"])["parameters"]
    current = {p["id"]: p["value"] for p in parameters}
    if len(current) != len(parameters):
        raise ValueError("--base has duplicate parameter IDs")
    if unknown := overrides.keys() - current.keys():
        raise ValueError(f"--parameters: unknown parameter IDs {sorted(unknown)}")
    changes = {name: value for name, value in overrides.items() if value != current[name]}
    if not changes:
        raise ValueError("--parameters must change at least one value from the base")
    return changes


def refresh_capabilities(base_tools, toolset):
    current = {item["tool"]: item for item in toolset}
    for capability in base_tools:
        tool = capability["tool"]
        if tool not in current:
            path = shutil.which(tool)
            current[tool] = {
                "tool": tool,
                "available": bool(path),
                "evidence": path or "현재 PATH에서 확인되지 않음",
            }
        current[tool]["required"] = capability["required"]
    return list(current.values())


def vary_design(base, preserve, change, parameters):
    generated = {"type", "id", "gameplay", "knowledge_refs", "acceptance", "capabilities"}
    data = {k: copy.deepcopy(v) for k, v in base.items() if k not in generated}
    data.update(base_prototype=base["id"], preserve=preserve, change=change)
    by_id = {p["id"]: p for p in data["design"]["parameters"]}
    for name, value in parameters.items():
        by_id[name].update(
            value=value,
            provenance={"kind": "experiment", "rationale": " ".join(change)},
        )
    return data


def finalize_spec(spec, scope, root):
    identity = {k: v for k, v in spec.items() if k not in ("id", "capabilities")}
    if spec.get("design") is not None:
        for generated in ("gameplay", "knowledge_refs", "acceptance"):
            del identity[generated]
    identity["capabilities"] = sorted(
        (
            {k: c[k] for k in ("tool", "available", "required")}
            for c in spec["capabilities"]
        ),
        key=lambda c: c["tool"],
    )
    spec["id"] = (
        scope
        + "-"
        + hashlib.sha256(
            json.dumps(
                identity, ensure_ascii=False, sort_keys=True, allow_nan=False
            ).encode()
        ).hexdigest()[:16]
    )
    catalog = load_catalog(root / "references/catalog.json")
    errors = validate_spec(spec, root, catalog=catalog)
    if errors:
        raise ValueError("; ".join(errors))
    return catalog


def brief_assets(spec, catalog):
    selected = set(spec.get("generation_inputs", []))
    eligible = [
        {
            "id": a["id"],
            "title": a["title"],
            "downloaded": a.get("downloaded", False),
            "description": a.get("description", ""),
            "url": a["url"],
        }
        for a in catalog.get("assets", [])
        if (not spec.get("design") or a["id"] in selected)
        and a["rights"]["permitted_uses"]["generation_input"] == "allowed"
        and (
            not spec["commercial_use"]
            or a["rights"]["permitted_uses"]["commercial_use"] == "allowed"
        )
    ]

    if spec.get("design"):
        return eligible

    def asset_dimension(item):
        text = (item["title"] + " " + item.get("description", "")).casefold()
        return (
            "2d"
            if any(
                t in text
                for t in (
                    "2d",
                    "sprite",
                    "tiny dungeon",
                    "ui pack",
                    "particle",
                    "platformer art",
                )
            )
            else "3d"
        )

    for item in eligible:
        item["dimension"] = asset_dimension(item)
    chosen = spec["visual"]["dimension"]
    candidates = [
        item
        for item in eligible
        if chosen == "undecided" or item["dimension"] == chosen
    ]
    if chosen == "undecided":
        candidates = [
            item
            for dim in ("2d", "3d")
            for item in [x for x in eligible if x["dimension"] == dim][:2]
        ]
    else:
        candidates = candidates[:4]
    return candidates


def brief_sections(spec, query, catalog):
    gameplay = spec["gameplay"]
    return {
        "what": {
            "request": query,
            "hypothesis": spec["hypothesis"],
            "loop": gameplay["core_loop"],
        },
        "how": {
            "specification_id": spec["id"],
            "inputs": gameplay["inputs"],
            "states": gameplay["states"],
            "rules": gameplay["rules"],
            "parameters": gameplay["parameters"],
        },
        "bake": {
            "start_project": "새 빈 로컬 프로젝트. 이미 제공되는 실행 템플릿은 없음",
            "visual": spec["visual"],
            "constraints": spec["constraints"],
            "generation_inputs": spec.get("generation_inputs", []),
            "assets": brief_assets(spec, catalog),
            "capabilities": spec["capabilities"],
            "fallback": "엔진 실행 도구가 없으면 Python 상태·입력 재생 검증부터 수행하고 실제 플레이 완료로 보고하지 않는다.",
        },
        "observe": {"status": "계획만 작성됨. 실행 증거 없음"},
        "judge": {
            "automatic": spec["acceptance"],
            "decision": "미실행, 채택 보류",
            "preserve": spec["preserve"],
            "change": spec["change"],
        },
    }


def composed_brief(data, query, root, toolset, commercial):
    spec = contracts.build_spec_from_design(data, toolset, root=root)
    design = spec["design"]
    request = design["request"]
    if query is not None and query != request:
        raise ValueError("query must match design.request exactly")
    if commercial and not spec["commercial_use"]:
        raise ValueError("--commercial requires commercial_use: true in the design")
    catalog = finalize_spec(spec, "design", root)
    readable = brief_sections(spec, request, catalog)
    readable["what"]["intents"] = design["intents"]
    readable["how"].update(
        tick_rate_hz=design["tick_rate_hz"],
        interactions=design["interactions"],
    )
    readable["bake"].update(
        method=(
            f"{', '.join(design['actors'])}의 초기 상태를 기본 도형으로 배치한다. "
            f"{design['tick_rate_hz']} Hz에서 행동별 발동·종료·취소와 사건 창을 표시한다."
        ),
        asset_plan="미수집 에셋은 직접 만든 기본 도형으로 대체한다.",
        unresolved=design["unresolved"],
    )
    measurements = design["measurements"]
    readable["observe"].update(
        replay=[m["scenario"] for m in measurements],
        targets=[m["observe"] for m in measurements],
        capture="시나리오마다 같은 초기 상태와 입력을 재생하고 관측 대상과 입력 수락·거절 이유를 tick별로 기록한다.",
        events=[event["id"] for action in design["actions"] for event in action["events"]],
    )
    readable["judge"]["human"] = [m["question"] for m in measurements]
    return {
        "specification": spec,
        "brief": readable,
        "evidence": contracts.design_evidence(design, root=root),
        "search_matches": search(root, request, limit=6),
    }


class Once(argparse.Action):
    def __call__(self, parser, namespace, values, option_string=None):
        if getattr(namespace, self.dest) is not None:
            parser.error(f"{option_string} may only be specified once")
        setattr(namespace, self.dest, values)


def parse_parameters(text):
    try:
        values = json.loads(text, object_pairs_hook=unique_json_pairs)
    except ValueError as error:
        raise ValueError(f"--parameters: {error}") from error
    if not isinstance(values, dict):
        raise ValueError("--parameters requires a JSON object")
    return values


def input_file(path):
    try:
        return read_mapping(path.read_text())
    except ValueError as error:
        raise ValueError(f"{path}: {error}") from error


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("query", nargs="?", help="Exact design.request or a simple legacy request")
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--design", type=Path, action=Once, help="YAML/JSON design from the project Skill")
    source.add_argument("--base", type=Path, action=Once, help="Validated baseline or brief envelope")
    parser.add_argument("--root", type=Path, action=Once)
    parser.add_argument("--commercial", action="store_true")
    parser.add_argument("--preserve", action="append")
    parser.add_argument("--change", action="append")
    parser.add_argument(
        "--parameters", action=Once,
        help="JSON parameter values; only existing supported keys",
    )
    parser.add_argument(
        "--spec-out", type=Path, action=Once, help="Write validated specification JSON to a new file"
    )
    args = parser.parse_args()
    base = None
    if args.base:
        doc = input_file(args.base)
        base = doc.get("specification", doc)
        if not isinstance(base, dict) or "specification" in base:
            raise ValueError("--base must contain a specification object")
    result = build_generation_brief(
        args.query,
        root=args.root or ROOT,
        base=base,
        preserve=args.preserve,
        change=args.change,
        commercial=args.commercial,
        parameters=parse_parameters(args.parameters) if args.parameters is not None else None,
        design=input_file(args.design) if args.design else None,
    )
    if args.spec_out:
        content = json.dumps(result["specification"], ensure_ascii=False, indent=2, allow_nan=False)
        with args.spec_out.open("x", encoding="utf-8") as stream:
            stream.write(content)
    print(json.dumps(result, ensure_ascii=False, indent=2, allow_nan=False))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError) as error:
        print(str(error), file=sys.stderr)
        raise SystemExit(2)
