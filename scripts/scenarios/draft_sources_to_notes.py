"""Scenario H1 (Draft MCP): an agent turns four sources (a Word brief, a budget workbook, a CSV, a web page saved
as HTML) into notes on a mood board, beside each other, and retries a call safely.

Targets, decided before running:
  - each source is read in ONE `file_read_text` call, and all notes of a source are made in ONE `items_create` call:
    two calls per source;
  - the same `items_create` sent again with its `idempotency_key` adds 0 cards and answers `idempotent_replay`;
  - with the change budget set to 3 a fourth changing call is refused with the limit and a wait, and reads still work.

Usage: `python scripts/scenarios/draft_sources_to_notes.py` after `cargo build -p fc-mcp` (pass the binary copy in
`FC_MCP`). It uses a throwaway project folder and deletes it.
"""

import io
import os
import shutil
import sys
import tempfile
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mcp_session import Session, ToolError  # noqa: E402


def docx(paragraphs):
    body = "".join(
        f'<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>' for style, text in paragraphs
    )
    xml = (
        '<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/'
        f'2006/main"><w:body>{body}</w:body></w:document>'
    )
    return zip_of({"word/document.xml": xml})


def xlsx(sheet_name, rows):
    main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
    rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    pkg = "http://schemas.openxmlformats.org/package/2006/relationships"
    cells = ""
    for r, row in enumerate(rows, 1):
        cells += f'<row r="{r}">'
        for c, value in enumerate(row):
            ref = f"{chr(65 + c)}{r}"
            cells += f'<c r="{ref}"><v>{value}</v></c>' if isinstance(value, (int, float)) else (
                f'<c r="{ref}" t="inlineStr"><is><t>{value}</t></is></c>'
            )
        cells += "</row>"
    return zip_of(
        {
            "[Content_Types].xml": '<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
            '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
            '<Default Extension="xml" ContentType="application/xml"/>'
            '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
            '<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>',
            "_rels/.rels": f'<?xml version="1.0"?><Relationships xmlns="{pkg}"><Relationship Id="rId1" Type="{rel}/officeDocument" Target="xl/workbook.xml"/></Relationships>',
            "xl/workbook.xml": f'<?xml version="1.0"?><workbook xmlns="{main}" xmlns:r="{rel}"><sheets><sheet name="{sheet_name}" sheetId="1" r:id="rId1"/></sheets></workbook>',
            "xl/_rels/workbook.xml.rels": f'<?xml version="1.0"?><Relationships xmlns="{pkg}"><Relationship Id="rId1" Type="{rel}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>',
            "xl/worksheets/sheet1.xml": f'<?xml version="1.0"?><worksheet xmlns="{main}"><sheetData>{cells}</sheetData></worksheet>',
        }
    )


def zip_of(parts):
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, content in parts.items():
            archive.writestr(name, content)
    return buffer.getvalue()


def lines_to_notes(text, source):
    """One note per non-empty line, saying where it came from."""
    return [
        {"key": f"{source}-{n}", "kind": {"Note": {"text": f"{line}\n— {source}"}}}
        for n, line in enumerate((line.strip() for line in text.splitlines()), 1)
        if line and not line.startswith("##")
    ]


def main():
    work = Path(tempfile.mkdtemp(prefix="fc-h1-"))
    try:
        sources = {
            "brief.docx": docx([("Title", "Haunted manor"), ("Normal", "Fog at dawn."), ("Heading1", "Look"), ("Normal", "Candles, no electric light.")]),
            "budget.xlsx": xlsx("Budget", [["Item", "Cost"], ["Fog machine", 120], ["Candles", 8.5]]),
        }
        for name, data in sources.items():
            (work / name).write_bytes(data)
        (work / "cast.csv").write_text("name,role\nAda,Ghost\nBen,Caretaker\n", encoding="utf-8")
        (work / "page.html").write_text(
            "<html><head><title>Old manors</title><script>track()</script></head><body><h2>Rooms</h2>"
            "<ul><li>Attic</li><li>Cellar</li></ul></body></html>",
            encoding="utf-8",
        )

        with Session(project=work / "project", allow_stale=True) as session:
            project = session.call("project_create", {"name": "Manor"})["boards"][0]
            guide = session.call("draft_guide", {})["guide"]
            assert "Never invent" in guide and "idempotency_key" in guide
            anchor = session.call(
                "item_create", {"board": project, "kind": {"Note": {"text": "Assumptions: tone is gothic; budget in euros."}}, "pos": {"x": 0, "y": 0}}
            )["items"][0]

            before = len(session.calls)
            for name in ["brief.docx", "budget.xlsx", "cast.csv", "page.html"]:
                read = session.call("file_read_text", {"file": {"path": str(work / name)}})
                print(f"{name}: {read['format']}, {read['total_chars']} chars, has_more={read['has_more']}")
                print("   " + read["text"].replace("\n", "\n   "))
                notes = lines_to_notes(read["text"], name)
                created = session.call(
                    "items_create", {"board": project, "items": notes, "idempotency_key": f"notes-{name}"}
                )
                print(f"   -> {len(created['items'])} notes")
            used = len(session.calls) - before
            print(f"calls for 4 sources: {used} (target 8)")
            assert used == 8

            board = session.call("board_read", {"board": project})
            count = len(board["items"])
            again = session.call(
                "items_create",
                {"board": project, "items": lines_to_notes(read["text"], "page.html"), "idempotency_key": "notes-page.html"},
            )
            assert again.get("idempotent_replay") is True
            assert len(session.call("board_read", {"board": project})["items"]) == count
            print(f"repeat with the same key: {count} cards before, {count} after, idempotent_replay=true")

            beside = session.call(
                "item_create", {"board": project, "kind": {"Note": {"text": "Question: which cellar?"}}, "near": anchor, "side": "below"}
            )["items"][0]
            print(f"note placed below the assumptions card: item {beside}")

            view = session.call("board_render", {"board": project, "max_side": 800})
            assert session.images, "board_render returned no picture"
            print(f"board_render: {len(session.images)} image block(s), {len(session.images[-1][1]) * 3 // 4} bytes, {view.get('items', '?')} items")

            try:
                session.call("file_read_text", {"file": {"url": "http://127.0.0.1:9/secret.pdf"}})
                raise SystemExit("a local address was fetched")
            except ToolError as refusal:
                print("local address refused:", str(refusal)[:110])

        os.environ["FC_MCP_CHANGES_PER_MINUTE"] = "3"
        with Session(project=work / "limited", allow_stale=True) as session:
            for number in range(3):
                session.call("project_create", {"name": f"P{number}"})
            try:
                session.call("project_create", {"name": "one too many"})
                raise SystemExit("the fourth change was accepted")
            except ToolError as refusal:
                print("fourth change refused:", str(refusal)[:150])
            print("a read still works:", len(session.call("workspace_tree", {})["result"]), "projects")
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print("scenario H1 passed")


if __name__ == "__main__":
    main()
