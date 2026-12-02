#!/usr/bin/env python3
"""Builds docs/tracker/index.html from docs/tracker/items.json: one page that shows what is still open in the
Motion, Design and mood board function lists, and what has been closed since the recount of 2026-12-02.

An agent that finishes an item sets its "status" to "done" and its "commit" to the short hash in items.json, then
runs this script. Statuses: missing, partial, server (needs accounts or sync), done.

    python3 scripts/tracker.py
"""
import html
import json
from collections import Counter, defaultdict
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ITEMS = ROOT / "docs" / "tracker" / "items.json"
PAGE = ROOT / "docs" / "tracker" / "index.html"
AREAS = ["Motion", "Design", "Mood board"]
STATUS_LABEL = {"missing": "Missing", "partial": "Partial", "server": "Needs server", "done": "Done"}

STYLE = """
:root { --bg:#F5F5F5; --panel:#FFFFFF; --line:#E6E6E6; --text:#1E1E1E; --muted:#5C5C5C; --accent:#0070D6;
  --missing:#C4352B; --partial:#9A6700; --server:#6B6B6B; --done:#1F7A3D; }
* { box-sizing:border-box; }
body { margin:0; background:var(--bg); color:var(--text); font:13px/1.4 Inter, system-ui, sans-serif; }
header { padding:24px 32px 8px; }
h1 { font-size:20px; margin:0 0 4px; font-weight:600; }
.sub { color:var(--muted); }
.cards { display:grid; grid-template-columns:repeat(3,1fr); gap:16px; padding:16px 32px; }
.card { background:var(--panel); border:1px solid var(--line); border-radius:12px; padding:16px; }
.card h2 { font-size:14px; margin:0 0 8px; font-weight:600; }
.big { font-size:28px; font-weight:600; }
.bar { display:flex; height:8px; border-radius:4px; overflow:hidden; background:var(--line); margin:8px 0; }
.bar span { display:block; }
.legend { display:flex; gap:12px; flex-wrap:wrap; color:var(--muted); font-size:12px; }
.dot { display:inline-block; width:8px; height:8px; border-radius:4px; margin-right:4px; }
.tools { display:flex; gap:8px; padding:0 32px 8px; flex-wrap:wrap; align-items:center; }
.tools button { border:1px solid var(--line); background:var(--panel); border-radius:6px; padding:4px 10px;
  font:inherit; cursor:pointer; }
.tools button.on { background:var(--accent); color:#FFF; border-color:var(--accent); }
.tools input { border:1px solid var(--line); border-radius:6px; padding:5px 10px; font:inherit; width:240px; }
main { padding:0 32px 48px; }
details { background:var(--panel); border:1px solid var(--line); border-radius:12px; margin:8px 0; }
summary { font-size:13px; padding:10px 16px; font-weight:600; cursor:pointer; }
details[open] summary { border-bottom:1px solid var(--line); }
summary small { color:var(--muted); font-weight:400; }
.row { display:grid; grid-template-columns:96px 1fr 104px; gap:12px; padding:8px 16px;
  border-bottom:1px solid var(--line); }
.row:last-child { border-bottom:0; }
.row .id { font-family:ui-monospace, monospace; color:var(--muted); }
.row .what { color:var(--muted); font-size:12px; margin-top:2px; }
.pill { justify-self:end; align-self:start; font-size:11px; font-weight:500; padding:1px 8px; border-radius:10px;
  color:#FFF; }
.pill.missing { background:var(--missing); } .pill.partial { background:var(--partial); }
.pill.server { background:var(--server); } .pill.done { background:var(--done); }
.row.done .fn { text-decoration:line-through; color:var(--muted); }
.hidden { display:none; }
@media (max-width: 900px) {
  header, .cards, .tools, main { padding-left:16px; padding-right:16px; }
  .cards { grid-template-columns:1fr; }
  .tools input { width:100%; }
  .row { grid-template-columns:72px 1fr; }
  .row .pill { grid-column:2; justify-self:start; }
}
"""

SCRIPT = """
// The page is rebuilt every time an item closes, and a viewer reloads it. What the reader had open (filters,
// search, open sections, scroll) is kept in localStorage and put back, so a rebuild never closes what they read.
const KEY = 'modde-tracker-view';
const saved = JSON.parse(localStorage.getItem(KEY) || '{}');
const state = { area: saved.area || 'all', status: saved.status || 'all', text: saved.text || '' };
const opened = new Set(saved.opened || []);
function save() {
  localStorage.setItem(KEY, JSON.stringify({ ...state, opened: [...opened], scroll: window.scrollY }));
}
function apply() {
  document.querySelectorAll('.row').forEach(row => {
    const okArea = state.area === 'all' || row.dataset.area === state.area;
    const s = row.dataset.status;
    const okStatus = state.status === 'all' || (state.status === 'open' ? (s === 'missing' || s === 'partial')
      : s === state.status);
    const okText = !state.text || row.textContent.toLowerCase().includes(state.text);
    row.classList.toggle('hidden', !(okArea && okStatus && okText));
  });
  document.querySelectorAll('details[data-key]').forEach(sec => {
    sec.classList.toggle('hidden', !sec.querySelector('.row:not(.hidden)'));
  });
  document.querySelectorAll('[data-pick]').forEach(b => {
    const [k, v] = b.dataset.pick.split(':'); b.classList.toggle('on', state[k] === v);
  });
  save();
}
document.querySelectorAll('details[data-key]').forEach(sec => {
  sec.open = opened.has(sec.dataset.key);
  sec.addEventListener('toggle', () => {
    if (sec.open) { opened.add(sec.dataset.key); } else { opened.delete(sec.dataset.key); }
    save();
  });
});
document.querySelectorAll('[data-pick]').forEach(b => b.onclick = () => {
  const [k, v] = b.dataset.pick.split(':'); state[k] = v; apply();
});
const search = document.getElementById('q');
search.value = state.text;
search.oninput = e => { state.text = e.target.value.toLowerCase(); apply(); };
let scrollTimer = 0;
window.addEventListener('scroll', () => { clearTimeout(scrollTimer); scrollTimer = setTimeout(save, 150); });
apply();
if (saved.scroll) { window.scrollTo(0, saved.scroll); }
"""


def bar(counts):
    total = sum(counts.values()) or 1
    parts = "".join(
        f'<span style="width:{100 * counts[s] / total:.2f}%;background:var(--{s})"></span>'
        for s in ["done", "partial", "missing", "server"]
    )
    return f'<div class="bar">{parts}</div>'


def legend(counts):
    return '<div class="legend">' + "".join(
        f'<span><i class="dot" style="background:var(--{s})"></i>{STATUS_LABEL[s]} {counts[s]}</span>'
        for s in ["done", "partial", "missing", "server"]
    ) + "</div>"


# The same page inside T3 Code's thread: its theme's colours, no page background.
EMBED_ROOT = """:root { --bg:transparent; --panel:var(--card); --line:var(--border); --text:var(--foreground);
  --muted:var(--muted-foreground); --accent:var(--primary); --missing:var(--destructive); --partial:var(--warning);
  --server:var(--muted-foreground); --done:var(--success); }
body { background:none; } header, .cards, .tools, main { padding-left:0; padding-right:0; }
.cards { grid-template-columns:repeat(3,1fr); gap:8px; }
.big { font-size:22px; }"""


def open_items(rows):
    return sum(1 for row in rows if row["status"] in ("missing", "partial"))


def main(is_embed=False):
    items = json.loads(ITEMS.read_text())
    by_area = {area: Counter(item["status"] for item in items if item["area"] == area) for area in AREAS}
    cards = []
    for area in AREAS:
        counts = by_area[area]
        total = sum(counts.values())
        closed = counts["done"]
        cards.append(
            f'<div class="card"><h2>{area}</h2><div class="big">{closed} / {total - counts["server"]}</div>'
            f'<div class="sub">built, of the items that need no server</div>{bar(counts)}{legend(counts)}</div>'
        )
    sections = defaultdict(list)
    for item in items:
        sections[(item["area"], item["section"])].append(item)
    blocks = []
    for (area, section), rows in sections.items():
        open_count = sum(1 for row in rows if row["status"] in ("missing", "partial"))
        lines = []
        for row in rows:
            what = html.escape(row["missing"].replace("`", ""))
            commit = f' · {html.escape(row["commit"])}' if row.get("commit") else ""
            lines.append(
                f'<div class="row {row["status"]}" data-area="{area}" data-status="{row["status"]}">'
                f'<div class="id">{html.escape(row["id"])}</div>'
                f'<div><div class="fn">{html.escape(row["function"].replace("`", ""))}</div>'
                f'<div class="what">{what}{commit}</div></div>'
                f'<span class="pill {row["status"]}">{STATUS_LABEL[row["status"]]}</span></div>'
            )
        blocks.append(
            f'<details data-key="{html.escape(area + " · " + section)}">'
            f'<summary>{area} · {html.escape(section)} <small>{open_count} open of {len(rows)}</small>'
            '</summary>' + "".join(lines) + "</details>"
        )
    area_buttons = "".join(
        f'<button data-pick="area:{value}">{label}</button>'
        for value, label in [("all", "All")] + [(area, area) for area in AREAS]
    )
    status_buttons = "".join(
        f'<button data-pick="status:{value}">{label}</button>'
        for value, label in [("open", "Open"), ("missing", "Missing"), ("partial", "Partial"),
                             ("server", "Needs server"), ("done", "Done"), ("all", "Everything")]
    )
    updated = datetime.now().strftime("%Y-%m-%d %H:%M")
    page = f"""<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Modde · what is left</title>
<style>{STYLE}{EMBED_ROOT if is_embed else ""}</style></head><body>
<header><h1>Modde Design · what is left</h1>
<div class="sub">Every item of the Motion (P0), Design and mood board function lists: built, partial, missing or
waiting for a server. Statuses from the recount of 2026-12-02 (docs/function-recount.md); "Done" with a commit was
closed after it. Updated {updated}.</div></header>
<div class="cards">{"".join(cards)}</div>
<div class="tools">{area_buttons}<span style="width:12px"></span>{status_buttons}
<input id="q" placeholder="Search id, function or what is missing"></div>
<main>{"".join(blocks)}</main><script>{SCRIPT}</script></body></html>"""
    if is_embed:
        # Inside the thread only the totals and each section's open count fit; the rows stay in index.html.
        summary = "".join(
            f'<div class="row"><div class="id">{area}</div><div class="fn">{html.escape(section)}</div>'
            f'<span class="pill partial">{open_items(rows)} open</span></div>'
            for (area, section), rows in sections.items()
        )
        page = (f'<!doctype html><html><head><meta charset="utf-8"><style>{STYLE}{EMBED_ROOT}</style></head><body>'
                f'<div class="cards">{"".join(cards)}</div><details open><summary>Open items per section</summary>'
                f'{summary}</details></body></html>')
    target = PAGE.with_name("embed.html") if is_embed else PAGE
    target.write_text(page)
    print(f"{target.relative_to(ROOT)}: {len(items)} items")


if __name__ == "__main__":
    import sys

    main(is_embed="--embed" in sys.argv)
