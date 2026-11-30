"""DA2 · Restyle: DA1's Customers screen in dark mode, then a new brand accent.

    cargo build -p fc-mcp && python3 scripts/scenarios/design_restyle.py

First the finding that made DA2 fail: the guide's own `fg3` (`#57534E` dark) is 2.4:1 on the dark surfaces, and
`design_check` reports every hint text in dark mode. Then the run on the fixed tokens (`customers_screen.TOKENS`):
one call puts the screen in dark mode (its answer checks the screen), one gives the brand a violet in both modes,
one renders and checks.

Targets (docs/scenarios/DA2-restyle.md): ≤ 3 calls for the restyle, `design_check` 0 (contrast) after each step,
the renders saved under target/scenarios/DA2/ and looked at.
"""

import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from customers_screen import GUIDE_FG3, build  # noqa: E402
from mcp_session import REPO, Session  # noqa: E402

OUT = REPO / "target" / "scenarios" / "DA2"
BRAND = {"brand": {"light": "#6D28D9", "dark": "#A78BFA"}, "on-brand": {"light": "#FFFFFF", "dark": "#0C0A09"}}


def screen(session, name):
    project = session.call("project_create", {"name": name})["boards"][0]
    return session.call("board_create", {"parent": project, "name": "Screens", "kind": "Design"})["boards"][0]


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    failures = []
    finding = Path("/tmp/fc-da2-guide")
    shutil.rmtree(finding, ignore_errors=True)
    with Session(finding) as session:
        board = screen(session, "Guide tokens")
        names = build(session, board, fg3=GUIDE_FG3)
        dark = session.call("design_apply", {"board": board, "ops": [
            {"op": "update", "node": names["screen"], "mode": "dark"}]})
        contrast = [problem for problem in dark["problems"] if problem["kind"] == "low_contrast"]
        print(f"finding: the guide's fg3 in dark mode gives {len(contrast)} contrast problems")
        for problem in contrast[:4]:
            print("  ", problem["message"])

    project = Path("/tmp/fc-da2")
    shutil.rmtree(project, ignore_errors=True)
    with Session(project) as session:
        board = screen(session, "Northwind")
        names = build(session, board)
        before = len(session.calls)
        dark = session.call("design_apply", {"board": board, "ops": [
            {"op": "update", "node": names["screen"], "mode": "dark"}]})
        brand = [{"name": name, "values": values} for name, values in BRAND.items()]
        session.call("variables_set", {"board": board, "variables": brand})
        render = session.call("design_render", {"board": board, "items": [names["screen"]],
                                                "save_to": str(OUT / "1-dark-brand.png")})
        restyle_calls = len(session.calls) - before
        print(f"restyle: {restyle_calls} calls; dark: {len(dark['problems'])} problems; "
              f"dark + brand: {render['problem_count']} problems")
        for problem in (dark["problems"] + render["problems"])[:10]:
            print("  ", problem)
        # The light version with the brand, for the record (not part of the restyle's budget).
        session.call("design_apply", {"board": board, "ops": [{"op": "update", "node": names["screen"], "mode": ""}]})
        light = session.call("design_render", {"board": board, "items": [names["screen"]],
                                               "save_to": str(OUT / "2-light-brand.png")})
        print(session.report())
        if restyle_calls > 3:
            failures.append(f"restyle took {restyle_calls} calls (> 3)")
        if dark["problems"] or render["problem_count"] or light["problem_count"]:
            failures.append("design_check found problems after the restyle")
        if not contrast:
            failures.append("the guide's dark fg3 no longer shows the contrast finding")
    print("renders:", OUT / "1-dark-brand.png", OUT / "2-light-brand.png")
    if failures:
        print("FAILED:")
        for failure in failures:
            print("  ", failure)
        sys.exit(1)
    print("DA2 passed")


if __name__ == "__main__":
    main()
