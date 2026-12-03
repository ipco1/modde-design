# Design A/B · Project a layered cover

Build a 640 × 480 transparent artboard in Design. Under a centered camera container, add two coincident
300 × 220 opaque planes, centered pivots, Y rotations of +38° and −38°, and an 800-world-unit camera distance.
Compare Preserve 3D and Flatten against
Pencil `EktsH`: `v2CGc`/`N9MaF9` and `A3Thft`/`NHdMv`. The PNG export section has light and dark
references `kFYgc`/`x6lyE` on the track sheet `J5YaM9`.

| Acceptance | Target |
|:--|:--|
| MCP fixture, edits and PNGs | ≤ 8 calls, excluding project and board setup |
| Intersecting planes | Eight samples ≥ 8 px from the seam or edges resolve the correct front color |
| Camera and inheritance | 800 → 600 changes the foreshortened edge; parent Y rotation moves preserved children; Flatten matches one parent plane |
| Landmarks | Four outer corners before and after the camera edit within 1 px of independent pinhole projection |
| Unaffected 2D | PNG bytes match after enabling then clearing 3D; DP3 remains ≤ 16 ms at 500 nodes in release |
| Canvas and PNG | Eight visible landmarks agree within 1 px, no extra opaque pixels |
| Person | Change camera, switch nested mode and export without help in < 3 minutes |

Run `python scripts/scenarios/design_ab_projected_cover.py` with the freshly built `FC_MCP` binary. The script
uses `mcp_session.py` and writes PNGs plus the project to `target/scenarios/projection-depth/`. The 2D restoration
and live canvas checks are independent of any screenshot of Pencil.

When building into a shared target, set `FC_MCP_BUILD_CONTEXT` to the absolute worktree path before building
`fc-mcp`, so Cargo does not reuse another worktree's cached Git stamp. Copy the executable before starting the
script. For the Windows remote build, point `FC_MCP` at `target\remote-win-projection-depth\fc-mcp.exe`.
The freshness check still compares the built-in Git stamp against this checkout.

## Result

| Date / build | Result | Evidence |
|:--|:--|:--|
| 2026-12-02 / Windows `b64769a50a-dirty` | MCP fixture passed | 8 calls after setup; 8 depth samples; 12 corner landmarks, worst error 0.549 px; all 3 projection PNGs inspected |
| 2026-12-02 / approved Linux builder | 9 targeted tests passed | Camera sampled at 800 and 600 with the same pose; vanishing point within 1 px; eight hit and color samples; shared preview raster and PNG pixel-identical at 1×; PNG bytes restored after clearing 3D; Flatten changes occlusion against an external plane; both paths reject translucent 2D ancestors |
| 2026-12-02 / approved Linux builder, release | DP3 headless hover and drag passed | 500 unprojected layers, 120 frames each; hover 0.144 ms avg / 0.157 ms worst, drag 0.873 ms avg / 0.934 ms worst |
| Not run | Person and live-window parity | The Windows app built on the remote builder. The app smoke launch was not authorized by the command runner. The DP3 headless bench does not measure live pan, zoom or select-all. |

For the person check, open the generated project on board **Cover**, select **Cover group**, edit Distance,
change the parent rotation and toggle Preserve 3D / Flatten. Select the artboard and use **Export PNG…**.
Projected selections still use ordinary 2D editing handles; select flattened children from Layers.

PNG is supported for a whole projected context or its containing artboard. SVG, HTML/CSS and Tailwind
hand-off, Lottie and Motion renders do not support this Design effect. The reference renderer uses one camera
per context, parallel projection inside Flatten, and bounded size, depth and sample budgets. It reports masks,
backdrop blur, blend modes, translucent 2D ancestors and unsupported layer kinds rather than silently presenting
a 2D substitute.
