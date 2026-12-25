"""Local evidence for design tests when the private originals are not installed."""

import json
import shutil
import tempfile
from pathlib import Path

from search import local_path

ROOT = Path(__file__).resolve().parents[1]


def blank_pdf(pages):
    kids = " ".join(f"{n + 3} 0 R" for n in range(pages))
    objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        f"<< /Type /Pages /Kids [{kids}] /Count {pages} /MediaBox [0 0 10 10] >>",
    ] + ["<< /Type /Page /Parent 2 0 R >>"] * pages
    content = "%PDF-1.4\n"
    offsets = ["0000000000 65535 f "]
    for number, body in enumerate(objects, 1):
        offsets.append(f"{len(content):010} 00000 n ")
        content += f"{number} 0 obj\n{body}\nendobj\n"
    return (
        content
        + f"xref\n0 {len(offsets)}\n"
        + "\n".join(offsets)
        + f"\ntrailer\n<< /Size {len(offsets)} /Root 1 0 R >>\nstartxref\n{len(content)}\n%%EOF\n"
    ).encode("ascii")


def design_library(case):
    catalog = json.loads((ROOT / "references/catalog.json").read_text())
    ids = {
        "ex-walking-04",
        "ex-walking-06",
        "saltmire-hitbox",
        "gpp-html-state-html",
        "game-ai-pro-6",
    }
    records = [doc for doc in catalog["documents"] if doc["id"] in ids]
    if all(local_path(ROOT, doc).is_file() for doc in records):
        return ROOT

    root = Path(case.enterClassContext(tempfile.TemporaryDirectory())).resolve()
    shutil.copytree(ROOT / "knowledge", root / "knowledge")
    (root / "references").mkdir()
    shutil.copy(ROOT / "references/search-terms.json", root / "references")
    for doc in records:
        ident = doc["id"]
        pdf = ident == "game-ai-pro-6"
        doc.pop("offline_path", None)
        doc.update(
            title=f"Test fixture {ident}",
            url=f"https://example.test/{ident}",
            filename="fixture.pdf" if pdf else "fixture.txt",
        )
        path = root / "originals" / ident / doc["filename"]
        path.parent.mkdir(parents=True)
        if pdf:
            path.write_bytes(blank_pdf(8))
        elif ident == "ex-walking-06":
            path.write_text("\n" * 111 + "test parameter\nhold_ms\n150\nend\n")
        else:
            path.write_text("Test source")
    (root / "references/catalog.json").write_text(json.dumps(catalog))
    return root
