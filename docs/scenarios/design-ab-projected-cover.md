# Design A/B · Project a layered cover

- **Who:** an agent over MCP, then a person in Design.
- **Brief:** build a layered cover with two intersecting planes, tweak the camera and parent, then compare the
  preview and exported picture before and after flattening. Follow the Pencil states on sheet `EktsH`.
- **Why it matters:** a layer that looks correct on the canvas must not change its depth order in the exported art.

## Targets

| Measure | Target |
|:--|:--|
| MCP calls to build, edit and export | At most 8, not counting setup |
| Projected corners and vanishing point | Within 1 px of the reference projection |
| Intersecting planes | The front color changes sides at the intersection; assert 8 sample pixels away from the seam |
| Hierarchy | Parent rotation changes the preserved child's projected bounds; flatten matches a single-plane projection |
| Preview versus export | Within 1 px at 8 visible landmarks; no unexpected opaque pixels |
| Flat 2D baseline | 0 changed pixels with 3D unset; the DP3 500-node scene stays within its 16 ms release target |
| Person | Can change perspective, switch depth inheritance, and export in under 3 minutes without help |

Use a 640 × 480 transparent artboard, two 300 × 220 opaque planes, a centered pivot, Y rotations of +38° and
−38°, and an 800 px perspective distance. Pick unrelated, high-contrast sample fills. Keep all eight depth
samples at least 8 px from the expected seam or projected edges to avoid antialiasing ambiguity. The mock
and test geometry are illustrative; they are not document defaults.

## How to run it

Run `python scripts/scenarios/design_ab_projected_cover.py` with `FC_MCP` pointing to the freshly downloaded
`target\remote-win-design-ab-t7\fc-mcp.exe`. The script uses `mcp_session.py` and saves the PNGs and project
under `target/scenarios/projection-depth/`.

People: open **Cover** in Design; select **Cover group**, change Distance from 800 to 600 px, rotate the
parent, and switch between Preserve 3D and Flatten. Select the artboard, choose **Export PNG…**, then compare
the edges and intersection. Record friction and the app build used. Projected selections use ordinary 2D
editing handles; use Layers to select flattened children. Pencil references: Preserve `v2CGc`/`N9MaF9`,
Flatten `A3Thft`/`NHdMv`, and PNG export `kFYgc`/`x6lyE`.

PNG supports a whole projected context or its containing artboard. SVG, code hand-off, Lottie and Motion
renders do not support this effect. The shared renderer uses one camera per context, parallel projection
inside Flatten, and bounded size, depth and sample budgets. It reports unsupported layer kinds, masks,
backdrop blur, blend modes and translucent 2D ancestors instead of silently substituting flat art.

## Status history

| Date | Commit | Result | Numbers | Notes |
|:--|:--|:--|:--|:--|
| 2026-12-02 | Windows `b64769a50a-dirty` | Candidate scenario passed | 8 calls after setup; 8 depth samples; 12 corner landmarks; worst error 0.549 px | Three projection PNGs inspected |
| 2026-12-02 | Remote Linux | 9 targeted tests passed | Pinhole and vanishing point within 1 px, shared raster and export pixel-identical at 1×, 2D bytes restored | Covered Flatten occlusion and rejected translucent 2D ancestors |
| 2026-12-02 | Remote Linux, release | DP3 headless hover and drag passed | 500 unprojected layers, 120 frames each; hover 0.157 ms worst, drag 0.934 ms worst | Live pan, zoom and select-all not measured |
| 2026-12-02 | Integrated Windows `8ada9d8b33-dirty` | Scenario and app launch passed | 8 calls after setup; 8 depth samples; 12 corners, worst error 0.549 px | Three PNGs inspected; the saved Flatten fixture opened in a responsive window |
| — | — | Person and live-window comparison not run | — | Shared-raster checks do not substitute for a window comparison |

Inventory reference: B13.1–B13.3.
