"""Writes the Google Fonts catalogue snapshot the app and fc-mcp list offline: crates/fc-fonts/data/google-fonts.tsv.

    python3 scripts/fonts/google_fonts_snapshot.py

Reads https://fonts.google.com/metadata/fonts (every family, no API key) and the licence folders of the
github.com/google/fonts repository (`apache/`, `ufl/`; every other family is under `ofl/`). The format is the one
`fc_fonts::google::parse_snapshot` reads, one family per line:

    family <TAB> category <TAB> normal weights / italic weights <TAB> popularity rank <TAB> licence

Weights are comma-separated numbers, 1–1000 ("400,700/400": regular and bold, and an italic regular). Categories: sans, serif, display,
handwriting, mono. Licences: ofl, apache, ufl. Run it when the snapshot is old; the app also refreshes the
catalogue from the network once a day into the user's cache.
"""

import json
import re
import urllib.request
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
OUT = REPO / "crates" / "fc-fonts" / "data" / "google-fonts.tsv"
METADATA = "https://fonts.google.com/metadata/fonts"
LICENCE_FOLDERS = {"apache": "https://api.github.com/repos/google/fonts/contents/apache",
                   "ufl": "https://api.github.com/repos/google/fonts/contents/ufl"}
CATEGORIES = {"Sans Serif": "sans", "Serif": "serif", "Display": "display", "Handwriting": "handwriting",
              "Monospace": "mono"}


def get(url):
    request = urllib.request.Request(url, headers={"User-Agent": "Frankencanvas snapshot script"})
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read().decode("utf-8")


def folder_name(family):
    """How google/fonts names a family's folder: lower case, letters and digits only."""
    return re.sub(r"[^a-z0-9]", "", family.lower())


def styles(fonts):
    normal, italic = [], []
    for key in fonts:
        is_italic = key.endswith("i")
        weight = int(key.rstrip("i"))
        if not 1 <= weight <= 1000:
            raise SystemExit(f"unexpected weight {key}")
        (italic if is_italic else normal).append(weight)
    return ",".join(map(str, sorted(normal))) + "/" + ",".join(map(str, sorted(italic)))


def main():
    text = get(METADATA)
    if text.startswith(")]}'"):
        text = text[4:]
    families = json.loads(text)["familyMetadataList"]
    licences = {}
    for licence, url in LICENCE_FOLDERS.items():
        for entry in json.loads(get(url)):
            licences[entry["name"]] = licence
    lines = []
    for family in sorted(families, key=lambda family: family["family"].lower()):
        name = family["family"]
        if "\t" in name or "\n" in name:
            raise SystemExit(f"bad family name {name!r}")
        category = CATEGORIES[family["category"]]
        licence = licences.get(folder_name(name), "ofl")
        lines.append(f"{name}\t{category}\t{styles(family['fonts'])}\t{family['popularity']}\t{licence}")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(lines)} families, {OUT.stat().st_size} bytes -> {OUT}")


if __name__ == "__main__":
    main()
