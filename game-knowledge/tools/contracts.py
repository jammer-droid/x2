"""Strict editorial contracts and live-catalog authorization for local knowledge."""

from __future__ import annotations

import datetime
import json
import re
from pathlib import Path
from typing import Annotated, Literal

import yaml
from composition import (
    check_design,
    check_parameter_sources,
    project_design,
    require_known,
)
from pydantic import (
    BaseModel,
    ConfigDict,
    Field,
    StringConstraints,
    ValidationError,
    field_validator,
    model_validator,
)

ROOT = Path(__file__).resolve().parents[1]
Text = Annotated[str, StringConstraints(strip_whitespace=True, min_length=1)]
Identifier = Annotated[str, StringConstraints(pattern=r"^[a-z0-9]+(?:[-_][a-z0-9]+)*$")]
Texts = Annotated[list[Text], Field(min_length=1)]
IDs = Annotated[list[Identifier], Field(min_length=1)]
Permission = Literal["allowed", "denied", "unknown"]
RELATIONS = (
    "uses",
    "requires",
    "enhances",
    "conflicts_with",
    "implemented_by",
    "visualized_by",
    "alternative_to",
    "validated_by",
    "inspired_by",
    "supported_by",
)


class UniqueLoader(yaml.SafeLoader):
    pass


# Dates remain strings so JSON and YAML have identical contracts.
UniqueLoader.yaml_implicit_resolvers = {
    key: [
        (tag, pattern)
        for tag, pattern in values
        if tag != "tag:yaml.org,2002:timestamp"
    ]
    for key, values in yaml.SafeLoader.yaml_implicit_resolvers.items()
}


def unique_mapping(loader, node, deep=False):
    loader.flatten_mapping(node)
    result = {}
    for key_node, value_node in node.value:
        key = loader.construct_object(key_node, deep=deep)
        if not isinstance(key, str):
            raise ValueError("mapping keys must be strings")
        if key in result:
            raise ValueError(f"duplicate field: {key}")
        result[key] = loader.construct_object(value_node, deep=deep)
    return result


UniqueLoader.add_constructor(
    yaml.resolver.BaseResolver.DEFAULT_MAPPING_TAG, unique_mapping
)


def read_mapping(text):
    from library import unique_json_pairs

    try:
        value = json.loads(text, object_pairs_hook=unique_json_pairs)
    except json.JSONDecodeError:
        try:
            value = yaml.load(text, Loader=UniqueLoader)
        except yaml.YAMLError as error:
            raise ValueError(f"invalid YAML: {error}") from error
    if not isinstance(value, dict):
        raise ValueError("document metadata must be a mapping")
    return value


def parse_frontmatter(text):
    lines = text.splitlines(keepends=True)
    if not lines or lines[0].strip() != "---":
        raise ValueError("missing frontmatter delimiter")
    for index, line in enumerate(lines[1:], 1):
        if line.strip() == "---":
            return read_mapping("".join(lines[1:index])), "".join(lines[index + 1 :])
    raise ValueError("missing closing frontmatter delimiter")


def read_frontmatter(path):
    return parse_frontmatter(Path(path).read_text())[0]


class Contract(BaseModel):
    model_config = ConfigDict(extra="forbid", strict=True)


class Permissions(Contract):
    analysis: Permission
    local_storage: Permission
    generation_input: Permission
    commercial_use: Permission
    modification: Permission
    redistribution: Permission


class License(Contract):
    type: Text


class Rights(Contract):
    license: License
    evidence_url: Text
    checked_at: Text
    permitted_uses: Permissions
    attribution: str

    @field_validator("evidence_url")
    @classmethod
    def https_url(cls, value):
        if not value.startswith("https://") or not value[8:].split("/")[0]:
            raise ValueError("HTTPS evidence URL required")
        return value

    @field_validator("checked_at")
    @classmethod
    def iso_date(cls, value):
        datetime.date.fromisoformat(value)
        if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", value):
            raise ValueError("ISO date required")
        return value


class CatalogEntry(BaseModel):
    model_config = ConfigDict(extra="allow", strict=True)
    id: Identifier
    title: Text
    rights: Rights


class CatalogSource(CatalogEntry):
    urls: Texts

    @field_validator("urls")
    @classmethod
    def urls_valid(cls, values):
        return [Rights.https_url(value) for value in values]


class CatalogMaterial(CatalogEntry):
    source_id: Identifier
    url: Text
    offline_path: Text | None = None

    @field_validator("offline_path")
    @classmethod
    def offline_path_valid(cls, value):
        if value and (
            Path(value).is_absolute() or ".." in Path(value).parts or "\\" in value
        ):
            raise ValueError("invalid offline_path")
        return value

    @field_validator("url")
    @classmethod
    def url_valid(cls, value):
        return Rights.https_url(value)


class CatalogDocument(CatalogMaterial):
    filename: Text
    offline_path: Text | None = None

    @field_validator("filename")
    @classmethod
    def filename_valid(cls, value):
        if (
            Path(value).name != value
            or value in (".", "..", "receipt.json")
            or "\\" in value
        ):
            raise ValueError("invalid original filename")
        return value


class Catalog(BaseModel):
    model_config = ConfigDict(extra="allow", strict=True)
    sources: list[CatalogSource]
    documents: list[CatalogDocument]
    assets: list[CatalogMaterial] = Field(default_factory=list)

    @model_validator(mode="after")
    def integrity(self):
        source_ids = [source.id for source in self.sources]
        if len(source_ids) != len(set(source_ids)):
            raise ValueError("duplicate source id")
        ids = [document.id for document in [*self.documents, *self.assets]]
        if len(ids) != len(set(ids)):
            raise ValueError("duplicate material id")
        for record in [*self.documents, *self.assets]:
            if record.source_id not in source_ids:
                raise ValueError(f"unknown source: {record.id}")
        return self


def validate_catalog(catalog):
    try:
        Catalog.model_validate(catalog)
    except ValidationError as error:
        return [str(error)]
    return []


class Relation(Contract):
    type: Literal[
        "uses",
        "requires",
        "enhances",
        "conflicts_with",
        "implemented_by",
        "visualized_by",
        "alternative_to",
        "validated_by",
        "inspired_by",
        "supported_by",
    ]
    target: Identifier


class Parameter(Contract):
    id: Identifier
    unit: Text
    description: Text


class Concept(Contract):
    id: Identifier
    type: Literal["Concept"]
    title: Text
    aliases: Texts
    dimensions: Annotated[list[Literal["any", "2d", "2.5d", "3d"]], Field(min_length=1)]
    genres: list[Text]
    goals: Texts
    applicable_when: Texts
    avoid_when: Texts
    related: list[Relation]
    parameters: list[Parameter]
    validation: Texts
    evidence: IDs

    @field_validator("aliases")
    @classmethod
    def bilingual_aliases(cls, values):
        if not any(re.search("[가-힣]", item) for item in values) or not any(
            re.search("[A-Za-z]", item) for item in values
        ):
            raise ValueError("Korean and English aliases required")
        if len(values) != len(set(values)):
            raise ValueError("duplicate aliases")
        return values

    @model_validator(mode="after")
    def unique_parameters(self):
        if "any" in self.dimensions and len(self.dimensions) != 1:
            raise ValueError(
                "any dimension cannot be combined with specific dimensions"
            )
        if len(set(self.dimensions)) != len(self.dimensions):
            raise ValueError("duplicate dimensions")
        if len({p.id for p in self.parameters}) != len(self.parameters):
            raise ValueError("duplicate parameter id")
        return self


class Source(Contract):
    kind: Text
    title: Text
    author: Text
    url: Text
    locator: Text

    @field_validator("url")
    @classmethod
    def https_url(cls, value):
        return Rights.https_url(value)


class Reference(Contract):
    id: Identifier
    type: Literal["Reference"]
    source_id: Identifier
    source: Source
    rights: Rights
    observations: Texts
    hypotheses: list[Text]
    transferable_principles: Texts


class Capability(Contract):
    tool: Text
    available: bool
    required: bool
    evidence: Text

    @model_validator(mode="after")
    def executable(self):
        if self.required and not self.available:
            raise ValueError("required capability is unavailable")
        return self


class ParameterValue(Parameter):
    value: Annotated[float, Field(allow_inf_nan=False)] | int | Text


class Gameplay(Contract):
    core_loop: Texts
    inputs: Texts
    states: Texts
    rules: Texts
    parameters: list[ParameterValue]


class Visual(Contract):
    dimension: Literal["undecided", "2d", "2.5d", "3d"]
    art_style: Text
    camera: Text
    motion: Text


Number = int | Annotated[float, Field(allow_inf_nan=False)]
Tick = int | Identifier
State = dict[Identifier, Identifier]


class Intent(Contract):
    id: Identifier
    text: Text
    targets: IDs


class Actor(Contract):
    states: Annotated[dict[Identifier, IDs], Field(min_length=1)]
    initial: State


class SourceValue(Contract):
    kind: Literal["source"]
    source_id: Identifier
    locator: Text


class ExperimentValue(Contract):
    kind: Literal["experiment"]
    rationale: Text


class ConceptParameter(Contract):
    concept: Identifier
    parameter: Identifier


class DesignParameter(Contract):
    id: Identifier
    unit: Text
    value: Number
    min: Number
    max: Number
    provenance: Annotated[SourceValue | ExperimentValue, Field(discriminator="kind")]
    concept_parameter: ConceptParameter | None = None

    @model_validator(mode="after")
    def in_range(self):
        if self.unit == "tick" and any(
            not isinstance(n, int) for n in (self.min, self.value, self.max)
        ):
            raise ValueError(f"{self.id}: tick values and bounds must be integers")
        if not self.min <= self.value <= self.max:
            raise ValueError(f"{self.id}: value outside parameter range")
        return self


class ActionStates(Contract):
    entry: State
    running: State
    finish: State
    cancel: State | None = None


class Event(Contract):
    id: Identifier
    window: Annotated[list[Tick], Field(min_length=2, max_length=2)]
    description: Text


class Action(Contract):
    id: Identifier
    actor: Identifier
    input: Identifier
    start: Identifier | None = None
    end: Identifier | None = None
    cancel: Identifier | None = None
    states: ActionStates
    duration: Tick
    priority: int
    events: list[Event]
    parameters: list[Identifier] = Field(default_factory=list)
    concepts: IDs
    sources: IDs | None = None


class Interaction(Contract):
    id: Identifier
    actions: Annotated[list[Identifier], Field(min_length=2, max_length=2)]
    policy: Literal["concurrent", "exclusive", "after"]
    description: Text


class Observation(Contract):
    events: list[Identifier] = Field(default_factory=list)
    states: list[Text] = Field(default_factory=list)
    parameters: list[Identifier] = Field(default_factory=list)


class Measurement(Contract):
    scenario: Text
    observe: Observation
    expected: Text
    question: Text


class Unresolved(Contract):
    question: Text
    critical: bool
    intents: list[Identifier] = Field(default_factory=list)
    actions: list[Identifier] = Field(default_factory=list)
    tools: list[Text] = Field(default_factory=list)


class Design(Contract):
    request: Annotated[str, StringConstraints(pattern=r"\S")]
    intents: Annotated[list[Intent], Field(min_length=1)]
    actors: Annotated[dict[Identifier, Actor], Field(min_length=1)]
    signals: Annotated[dict[Identifier, Text], Field(min_length=1)]
    tick_rate_hz: (
        Annotated[int, Field(gt=0)] | Annotated[float, Field(gt=0, allow_inf_nan=False)]
    )
    parameters: list[DesignParameter]
    actions: Annotated[list[Action], Field(min_length=1)]
    interactions: list[Interaction]
    measurements: Annotated[list[Measurement], Field(min_length=1)]
    unresolved: list[Unresolved]

    @model_validator(mode="after")
    def coherent_design(self):
        check_design(self)
        return self


class CommonSpecification(Contract):
    base_prototype: Text | None
    hypothesis: Text
    preserve: list[Text]
    change: Texts
    visual: Visual
    constraints: list[Text]
    generation_inputs: list[Identifier] = Field(default_factory=list)
    commercial_use: bool = False

    @model_validator(mode="after")
    def variation_preserves(self):
        if self.base_prototype is not None and not self.preserve:
            raise ValueError("variation must state what is preserved")
        return self


class DesignInput(CommonSpecification):
    id: Identifier = "design-draft"
    base_prototype: Text | None = None
    design: Design


class Specification(CommonSpecification):
    id: Identifier
    type: Literal["Specification"]
    capabilities: list[Capability]
    gameplay: Gameplay
    knowledge_refs: IDs
    acceptance: Texts
    design: Design | None = None

    @model_validator(mode="after")
    def known_tools(self):
        if self.design:
            tools = {capability.tool for capability in self.capabilities}
            for item in self.design.unresolved:
                require_known(item.tools, tools, "unresolved tool")
        return self


class ExperimentResult(Contract):
    observations: list[Text]
    artifacts: list[Text]


class Decision(Contract):
    status: Literal["accepted", "rejected", "deferred"]
    reason: Text


class Experiment(Contract):
    id: Identifier
    type: Literal["Experiment"]
    goal: Text
    baseline: Text | None
    candidate: Text
    fixed_conditions: Texts
    result: ExperimentResult
    decision: Decision
    scope: Texts
    remaining_questions: list[Text]

    @model_validator(mode="after")
    def decision_evidence(self):
        if self.decision.status != "deferred" and not self.result.artifacts:
            raise ValueError("accepted/rejected experiment requires evidence artifacts")
        return self


class Skill(Contract):
    name: Annotated[
        str,
        StringConstraints(
            min_length=1, max_length=64, pattern=r"^[a-z0-9]+(?:-[a-z0-9]+)*$"
        ),
    ]
    description: Annotated[
        str, StringConstraints(strip_whitespace=True, min_length=1, max_length=1024)
    ]
    license: str | None = None
    compatibility: str | None = None
    metadata: dict[str, str] = Field(default_factory=dict)
    allowed_tools: str | None = Field(default=None, alias="allowed-tools")


MODELS = {
    "Concept": Concept,
    "Reference": Reference,
    "Specification": Specification,
    "Experiment": Experiment,
}


def load_documents(root=ROOT):
    documents = {}
    for path in sorted((Path(root) / "knowledge").rglob("*.md")):
        if path.name == "README.md":
            continue
        metadata, body = parse_frontmatter(path.read_text())
        ident = metadata.get("id")
        if not isinstance(ident, str) or ident in documents:
            raise ValueError(f"missing or duplicate document id: {path}")
        documents[ident] = {"metadata": metadata, "body": body, "path": path}
    return documents


def model_errors(metadata, body="", path=None):
    if not isinstance(metadata, dict):
        return ["metadata must be a mapping"]
    try:
        if path and Path(path).name == "SKILL.md":
            Skill.model_validate(metadata)
            if metadata["name"] != Path(path).parent.name:
                return ["Skill name differs from directory"]
            aliases = [
                ("입력", "Inputs"),
                ("절차", "Procedure"),
                ("도구", "Tools"),
                ("출력", "Outputs"),
                ("검증", "Validation"),
                ("종료 조건", "Stop conditions"),
            ]
            sections = dict(
                (m.group(1).strip().casefold(), m.group(2).strip())
                for m in re.finditer(
                    r"^##\s+([^\n]+)\n(.*?)(?=^##\s|\Z)", body, re.M | re.S
                )
            )
            return [
                f"missing Skill section: {ko}"
                for ko, en in aliases
                if not (sections.get(ko) or sections.get(en.casefold()))
            ]
        kind = metadata.get("type")
        model = MODELS.get(kind) if isinstance(kind, str) else None
        if model is None:
            return ["unknown contract type"]
        model.model_validate(metadata)
    except (ValidationError, ValueError) as error:
        return [str(error)]
    return []


def reference_errors(metadata, records):
    source_id = metadata.get("source_id")
    record = records.get(source_id) if isinstance(source_id, str) else None
    if record is None:
        return ["unknown Reference source_id"]
    errors = []
    source = metadata.get("source")
    if not isinstance(source, dict) or source.get("url") != record.get("url"):
        errors.append("Reference URL differs from catalog source")
    if metadata.get("rights") != record.get("rights"):
        errors.append("Reference rights differ from catalog source")
    return errors


def document_errors_and_links(ident, documents, records):
    document = documents[ident]
    metadata = document.get("metadata") if isinstance(document, dict) else None
    errors = [f"{ident}: {error}" for error in model_errors(metadata)]
    links = set()
    if not isinstance(metadata, dict):
        return errors, links
    if metadata.get("id") != ident:
        errors.append(f"document id differs from lookup key: {ident}")
    if ident in records:
        errors.append(f"duplicate catalog/document id: {ident}")
    if metadata.get("type") == "Reference":
        errors.extend(
            f"{ident}: {error}" for error in reference_errors(metadata, records)
        )
        source_id = metadata.get("source_id")
        if isinstance(source_id, str) and source_id in records:
            links.add(source_id)
    evidence_items = metadata.get("evidence")
    for evidence in evidence_items if isinstance(evidence_items, list) else []:
        if (
            not isinstance(evidence, str)
            or evidence not in documents
            and evidence not in records
        ):
            errors.append(f"missing evidence: {ident} -> {evidence}")
        else:
            links.add(evidence)
    relations = metadata.get("related")
    for relation in relations if isinstance(relations, list) else []:
        target = relation.get("target") if isinstance(relation, dict) else None
        if (
            not isinstance(target, str)
            or target not in documents
            and target not in records
        ):
            errors.append(f"missing related target: {ident}")
        else:
            links.add(target)
    return errors, links


def validate_selected_documents(selected, documents, records):
    errors = []
    visited = set()
    pending = list(selected)
    while pending:
        ident = pending.pop()
        if ident in visited:
            continue
        visited.add(ident)
        if ident in documents:
            document_errors, links = document_errors_and_links(
                ident, documents, records
            )
            errors.extend(document_errors)
            pending.extend(sorted(links - visited))
    return errors


def evidence_context(root, catalog=None, documents=None):
    from library import load_catalog

    if catalog is None:
        catalog = load_catalog(Path(root) / "references/catalog.json")
    if errors := validate_catalog(catalog):
        raise ValueError("; ".join(errors))
    documents = documents if documents is not None else load_documents(root)
    records = {
        r["id"]: r
        for section in ("documents", "assets")
        for r in catalog.get(section, [])
    }
    if overlap := set(records).intersection(documents):
        raise ValueError(f"duplicate catalog/document id: {sorted(overlap)}")
    return documents, records


def knowledge_path(root, documents, ident):
    path = documents[ident].get("path")
    if not path or not isinstance(path, (Path, str)):
        raise ValueError(f"missing knowledge path: {ident}")
    path = Path(path).absolute()
    if (
        not path.is_relative_to(root / "knowledge")
        or path != path.resolve()
        or "_intake" in path.parts
        or not path.is_file()
        or read_frontmatter(path).get("id") != ident
    ):
        raise ValueError(f"invalid knowledge path: {ident}")
    return path


def concept_sources(concept, documents, records):
    sources = {}
    for ident in concept["evidence"]:
        if ident in records:
            sources.setdefault(ident, None)
        else:
            reference = documents[ident]["metadata"]
            if reference["type"] != "Reference":
                raise ValueError(f"expected Reference or material: {ident}")
            sources[reference["source_id"]] = ident
    return sources


def resolve_evidence(design, root, documents, records):
    from search import local_path

    root = Path(root).resolve()
    result = []
    for action in design.actions:
        available = set()
        for ident in action.concepts:
            concept = documents.get(ident, {}).get("metadata")
            if not concept or concept["type"] != "Concept":
                raise ValueError(f"expected Concept: {ident}")
            known = concept_sources(concept, documents, records)
            available.update(known)
            references = []
            for source_id, review in known.items():
                if action.sources and source_id not in action.sources:
                    continue
                record = records[source_id]
                uses = record["rights"]["permitted_uses"]
                if uses["analysis"] != "allowed":
                    raise ValueError(f"analysis not allowed: {source_id}")
                if review:
                    path = knowledge_path(root, documents, review)
                    locator = documents[review]["metadata"]["source"]["locator"]
                else:
                    path = local_path(root, record)
                    if uses["local_storage"] != "allowed" or not path.is_file():
                        raise ValueError(
                            f"missing permitted local source path: {source_id}"
                        )
                    locator = path.name
                references.append(
                    {
                        "id": source_id,
                        "title": record["title"],
                        "url": record["url"],
                        "path": str(path),
                        "locator": locator,
                    }
                )
            if not references:
                raise ValueError(f"{action.id}: no selected source for Concept {ident}")
            result.append(
                {
                    "action": action.id,
                    "concept": ident,
                    "path": str(knowledge_path(root, documents, ident)),
                    "references": references,
                }
            )
        require_known(action.sources or [], available, f"{action.id} source")
    check_parameter_sources(design, result, documents)
    return result


def design_evidence(design, root=ROOT):
    design = Design.model_validate(design)
    documents, records = evidence_context(root)
    selected = [ident for action in design.actions for ident in action.concepts]
    if errors := validate_selected_documents(selected, documents, records):
        raise ValueError("; ".join(errors))
    return resolve_evidence(design, root, documents, records)


def build_spec_from_design(data, capabilities, root=ROOT):
    draft = DesignInput.model_validate(data)
    spec = {
        **draft.model_dump(exclude={"design"}),
        "type": "Specification",
        "capabilities": capabilities,
        "design": draft.design.model_dump(exclude_unset=True),
        **project_design(draft.design),
    }
    errors = validate_spec(spec, root)
    if errors:
        raise ValueError("; ".join(errors))
    return spec


def validate_spec(value, root=ROOT, catalog=None, documents=None):
    try:
        if isinstance(value, (str, Path)):
            text = Path(value).read_text()
            metadata = (
                parse_frontmatter(text)[0]
                if Path(value).suffix == ".md"
                else read_mapping(text)
            )
        else:
            metadata = value
        if isinstance(metadata, dict) and "specification" in metadata:
            metadata = metadata["specification"]
        spec = Specification.model_validate(metadata)
        if spec.design:
            for key, expected in project_design(spec.design).items():
                if metadata[key] != expected:
                    raise ValueError(f"{key} differs from design")
        documents, records = evidence_context(root, catalog, documents)
        selected = metadata["knowledge_refs"] + metadata.get("generation_inputs", [])
        errors = validate_selected_documents(selected, documents, records)
        if spec.design and not errors:
            resolve_evidence(spec.design, root, documents, records)
    except (ValueError, OSError) as error:
        return [str(error)]
    for ident in metadata["knowledge_refs"]:
        if ident not in documents and ident not in records:
            errors.append(f"unknown knowledge reference: {ident}")
    for ident in metadata.get("generation_inputs", []):
        record = records.get(ident)
        if ident in documents:
            document = documents[ident]
            doc = document.get("metadata") if isinstance(document, dict) else None
            if not isinstance(doc, dict):
                continue
            if doc.get("type") != "Reference":
                errors.append(
                    f"generation input must identify source material: {ident}"
                )
                continue
            source_id = doc.get("source_id")
            record = records.get(source_id) if isinstance(source_id, str) else None
        if record is None:
            errors.append(f"unknown generation input: {ident}")
            continue
        try:
            rights = Rights.model_validate(record.get("rights"))
            if rights.permitted_uses.generation_input != "allowed":
                errors.append(f"generation_input not allowed: {ident}")
            if (
                metadata.get("commercial_use")
                and rights.permitted_uses.commercial_use != "allowed"
            ):
                errors.append(f"commercial_use not allowed: {ident}")
        except ValidationError:
            errors.append(f"invalid generation input rights: {ident}")
    return errors


def validate_knowledge(root, catalog):
    try:
        documents = load_documents(root)
    except ValueError as error:
        return [str(error)]
    records = {
        r["id"]: r
        for section in ("documents", "assets")
        for r in catalog.get(section, [])
    }
    errors = []
    for ident in documents:
        document_errors, _ = document_errors_and_links(ident, documents, records)
        errors.extend(document_errors)
    for path in sorted((Path(root) / "skills").glob("*/SKILL.md")):
        try:
            metadata, body = parse_frontmatter(path.read_text())
            errors.extend(f"{path}: {e}" for e in model_errors(metadata, body, path))
        except ValueError as error:
            errors.append(f"{path}: {error}")
    paths = list((Path(root) / "schemas/examples").glob("*.yaml"))
    paths += [
        path
        for path in (Path(root) / "experiments").rglob("*")
        if path.suffix in (".yaml", ".yml", ".json", ".md") and path.name != "README.md"
    ]
    for path in sorted(paths):
        try:
            metadata = (
                read_frontmatter(path)
                if path.suffix == ".md"
                else read_mapping(path.read_text())
            )
            errors.extend(f"{path.name}: {e}" for e in model_errors(metadata))
            if metadata.get("type") == "Specification":
                errors.extend(
                    f"{path.name}: {e}"
                    for e in validate_spec(metadata, root, catalog, documents)
                )
            if metadata.get("type") == "Experiment":
                result = metadata.get("result")
                artifacts = (
                    result.get("artifacts", []) if isinstance(result, dict) else []
                )
                for artifact in artifacts if isinstance(artifacts, list) else []:
                    if not isinstance(artifact, str):
                        continue
                    if not (Path(root) / artifact).is_file():
                        errors.append(f"missing experiment artifact: {artifact}")
        except (ValueError, OSError) as error:
            errors.append(f"{path.name}: {error}")
    return errors
