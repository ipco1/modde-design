//! "Recent" (kit G-07): the colours chosen in the picker during this session, newest first. They are interface
//! memory, like the page colours: nothing is saved with the project and nothing syncs.

use eframe::egui::{Context, Id};
use fc_core::Rgba;

/// How many the row keeps: the picker is 232 px wide, and eight 20 px swatches with their gaps fit in it.
pub(super) const MAX_RECENT: usize = 8;

fn list_id() -> Id {
    Id::unique("fc-picker-recent-colors")
}

/// The recent colours, newest first.
pub(super) fn current(ctx: &Context) -> Vec<Rgba> {
    ctx.data(|data| data.get_temp::<Vec<Rgba>>(list_id())).unwrap_or_default()
}

/// Puts `color` first. A colour already in the list (the same channels, whatever its opacity) moves up instead of
/// repeating, and the oldest drops off past [`MAX_RECENT`].
pub(super) fn remember(ctx: &Context, color: Rgba) {
    let mut colors = current(ctx);
    colors.retain(|known| known.0[..3] != color.0[..3]);
    colors.insert(0, color);
    colors.truncate(MAX_RECENT);
    ctx.data_mut(|data| data.insert_temp(list_id(), colors));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_colour_comes_first_and_a_repeat_moves_up() {
        let ctx = Context::default();
        remember(&ctx, Rgba::rgb(1, 1, 1));
        remember(&ctx, Rgba::rgb(2, 2, 2));
        remember(&ctx, Rgba([1, 1, 1, 128]));
        assert_eq!(current(&ctx), [Rgba([1, 1, 1, 128]), Rgba::rgb(2, 2, 2)]);
    }

    #[test]
    fn the_list_keeps_the_newest_eight() {
        let ctx = Context::default();
        for shade in 0..12u8 {
            remember(&ctx, Rgba::rgb(shade, 0, 0));
        }
        let colors = current(&ctx);
        assert_eq!(colors.len(), MAX_RECENT);
        assert_eq!(colors[0], Rgba::rgb(11, 0, 0));
    }
}
