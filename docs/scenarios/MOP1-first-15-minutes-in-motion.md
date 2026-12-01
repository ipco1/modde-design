# MOP1 · First 15 minutes in Motion

- **Who:** a person in the app (the owner or Sebastian), who knows After Effects or Figma Motion, with no help.
- **Brief:** open a Design frame in Motion, animate it with keys (the diamond and auto-key), move layers in time,
  change an easing, play it, export a GIF and send the animation to Draft.
- **Why it matters:** Motion is a launch mode (owner, 2026-11-30). Agents can't click, so a person has to say the
  screen works before the judges try it.

## Targets

| Measure | Target |
|:--|:--|
| Blockers (a step that can't be done at all) | 0 |
| "How do I…?" questions | ≤ 3 |
| After Effects keys | Space, J/K, I/O, Home/End, Page Up/Down, P/S/R/T/U, Alt+Shift+P/S/R/T, F9, `[` `]`, Ctrl+D work as in AE |
| Friction log | written below, with what was slow or surprising |

## Before you start

```bash
cargo run -- /tmp/fc-mop1     # a throwaway project
```

Pick **Design** in the mode switcher (it makes a design space with a Desktop frame), draw two or three shapes and a
text inside the frame, then pick **Motion**.

## Checklist (tick what worked, write what didn't)

Each step has a headless test that drives the same code with synthetic input (`crates/fc-app/src/motion/tests.rs`);
the test passing means the step can work, not that it feels right.

| # | Step | What should happen | Test |
|:--|:--|:--|:--|
| 1 | Pick **Motion** in the top bar | Motion opens on the frame (made a composition, tab "Desktop" at the bottom); the browser on the left lists the page and its frames, the Output section is at the top of the right panel | `entering_motion_on_a_design_space_makes_the_frames_composition_and_opens_its_tab`; `topbar::motion_from_a_draft_board_opens_a_design_space_and_animates_its_frame` |
| 2 | Click a shape in the viewer; in the right panel click the ◆ of **Opacity**, move the playhead (drag the ruler) to 0.5 s, type 100 in Opacity | a key at 0 and one at 0.5 s; the ◆ fills when the playhead is on a key | `the_diamond_adds_a_key_at_the_playhead_and_a_second_click_removes_it`; `a_click_in_the_viewer_selects_the_layer_under_it_and_empty_space_clears` |
| 3 | Turn on **Record** (the round button in the toolbar), go to 1 s, drag the shape in the viewer | red border and "Recording"; position keys at 1 s; the motion path shows | `with_recording_on_dragging_a_layer_in_the_viewer_writes_position_keys_at_the_playhead` |
| 4 | Record off, drag another shape | it moves in the design (no key) | `without_recording_dragging_an_unanimated_layer_moves_the_design_instead` |
| 5 | Select a layer, Alt+Shift+P, then the ◆ button of the toolbar | position keys; then position, scale, rotation and opacity keys at the playhead | `alt_shift_p_sets_position_keys_on_the_selection_and_the_add_keys_button_sets_transform_keys` |
| 6 | In the timeline, drag a layer's bar later; drag its right end left | the bar and its keys move on whole frames; the end trims the out point | `dragging_a_layer_bar_moves_the_layer_and_its_keys_and_the_bar_with_them`, `dragging_a_bars_end_trims_its_out_point_and_leaves_the_keys` |
| 7 | Open a layer (its caret), drag a key; select two layers and use the toolbar's magic wand → Stagger | the key lands on a frame; layers 0.1 s apart | `dragged_keys_land_on_the_frame_grid`, `stagger_puts_the_selected_layers_one_interval_apart` |
| 8 | Right-click a key → **Easy ease**; select a key and press F9, Ctrl+Alt+H | the key turns round (eased) or square (hold); the graph editor (chart icon, Shift+F3) shows the curve | `the_easing_menu_of_a_key_sets_linear_ease_in_and_ease_out_on_the_right_sides`, `f9_eases_both_sides_of_the_selected_keys_and_ctrl_alt_h_holds`, `a_right_click_on_a_key_opens_the_easing_menu_for_it` |
| 9 | Space; Space; Home; Page Down; K; J; End; I; O | plays and pauses where it is; start; one frame; next / previous key; end; the layer's in and out | `space_plays_and_pauses_and_page_down_home_end_j_k_i_o_move_the_playhead` |
| 10 | P, S, R, T, U; Shift+P | only that property under each layer; U the animated ones; Shift adds | `draft_and_design_keys_do_not_fire_in_motion_and_p_s_r_t_reveal_properties` |
| 11 | `[` with the playhead at 0.5 s; Ctrl+C, select another layer, Ctrl+V; Delete; Ctrl+D | the layer starts at the playhead; keys pasted at the playhead; deleted; the layer duplicated with its keys | `brackets_move_the_selected_layer_to_start_or_end_at_the_playhead`, `delete_removes_the_selected_keys_and_ctrl_c_ctrl_v_pastes_them_on_another_layer_at_the_playhead`, `ctrl_d_duplicates_a_layer_with_its_keys` |
| 12 | Output section: Format **GIF**, then **Export** | the Render queue tab opens with the item rendering and its progress; a toast "Rendered Desktop.gif" with "Show file"; the file in `/tmp/fc-mop1/renders/` plays | `export_renders_a_gif_of_the_composition_into_the_projects_renders_folder` |
| 13 | Right-click the frame in the browser → **Send to Draft** | a toast with "Open in Draft"; on the Draft board a card that plays the animation; double-click it: the lightbox over a darkened board with "Edit in Motion" and fullscreen; Esc closes | `send_to_draft_puts_a_linked_card_on_the_project_board_and_its_double_click_opens_the_lightbox`, `a_frame_preview_of_a_composition_renders_a_loop_of_frames_on_its_worker` |
| 14 | Ctrl+Z a few times | each gesture undoes as one step | app journal (every edit is one `Command::Motion`) |

## Status history

| Date | Commit | Result | Notes |
|:--|:--|:--|:--|
| 2026-12-01 | branch `feat/motion-app` | **ready for a person** | built; every step has a passing headless test; nobody has used it yet |

## Friction log

(For the person running it.)

## Known gaps before the run (so they aren't reported as surprises)

- The anchor point tool (Y), the pen (G) and the work area (B, N) are not in Motion yet; the pen is in Design.
- Matte and Parent & Link show "None" (P1 in the spec); labels can't be recoloured; Mode shows the blend mode
  without a menu.
- The graph editor moves keys in time only; handles and values are edited through the easing menu and Custom….
- Shortcuts can be switched off in Preferences but not reassigned yet (the editor is MO27.1.2).
- Rendering a big screen is slow in a dev build (MOA2: 31.7 s for 60 frames of 467 nodes); the app stays usable
  meanwhile.

## Inventory rows it touches (reference only)

`docs/motion-funciones.md` MO1.1, MO1.2, MO2.1–MO2.4, MO3.1–MO3.4, MO4.1–MO4.3, MO4.6, MO5.1–MO5.4, MO5.6, MO6.1–MO6.3,
MO7.1–MO7.5, MO7.7, MO8.1–MO8.6, MO8.11, MO9.2, MO9.3, MO10.1–MO10.4, MO10.6, MO10.7, MO11.1–MO11.3, MO12.1, MO13.4,
MO22.1–MO22.4, MO23.1–MO23.5, MO27.1 (defaults), Appendix A, MO28.
