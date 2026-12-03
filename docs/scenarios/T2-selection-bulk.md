# T2 · Restyle a set of product cards

**Job:** Find matching layers in a crowded design board without changing unrelated cards, then resize and recolour those layers and update their text labels in batches.

**Agent targets:** At most 16 calls including setup and render. Select exactly two visible siblings with the same fill and appearance (three with the same stroke); match two title layers by font; invert within the same parent without including hidden layers or crossing into another frame. Read the cards as a smart row with a 60-unit gap. Apply a single batch to change both cards' fill, stroke and width; a second batch changes both labels' text and font size without changing other layers. An undo after the second batch restores both labels and keeps the card edits. Verify a final render is returned.

**People targets:** On an equivalent design board, open Select on one card and verify the resulting selection against the Layers panel. Select two cards with different widths and verify the width field reads Mixed; set both widths in one edit. Use Undo once to restore the original pair of widths. Repeat with two titles and their font size. Select three free cards on a line; set their gap to 8, drag the last before the first in the inspector, and undo the reorder once. Check the context menu and inspector in both themes.

**Relative input target (B6.7):** Edit widths 41.5 and 70 in a single Mixed field with `Mixed+100.25`. The widths
become 141.75 and 170.25 without rounding. One undo restores both original values.

**Script:** `scripts/scenarios/design_selection_bulk.py`, with a fresh `fc-mcp` via `mcp_session.py`.

**Status:** Agent pass on `0.1.2+6e048174ec-dirty` in 16 calls. Returned two same-fill/appearance layers, three same-stroke layers, two same-font layers and three inverted layers. Smart read found a 60-unit gap. One undo restored both labels without reverting the card edits, and the final PNG showed the two edited cards and the unchanged control. The people pass has not been run.
