//! Group (Design, B3.5): draws nothing itself; its members draw themselves, and its box (theirs) shows as the
//! selection outline when the group is picked. A mask group's mask is left out by the paint loop
//! (`design/groups.rs`).

use super::{Card, CardPaint, CardView};
use fc_core::V2;

pub struct GroupCard;

impl Card for GroupCard {
    fn paint(&self, _paint: &mut CardPaint<'_>, _view: &CardView<'_>) -> Option<V2> {
        None
    }

    fn is_size_editable(&self) -> bool {
        true
    }
}
