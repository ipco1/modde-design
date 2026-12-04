//! "Import into Draft" after a render (spec MO23.3.2): the card a finished file becomes on the Draft board. The app
//! and the MCP server each add the file to the project's assets (`assets::import_file`) and send this command; the
//! rule of which file and which board is theirs.

use crate::assets::ImportedAsset;
use crate::command::{self, Command, ItemCreate};
use crate::model::{Document, ItemKind};
use crate::workspace::BoardId;

/// The `ItemCreate` that puts `asset` on `board` (whose document is `draft`) in free space, named `name`.
pub fn media_card(draft: &Document, board: BoardId, asset: &ImportedAsset, name: &str) -> Command {
    let size = asset.card_size();
    Command::ItemCreate(ItemCreate {
        board,
        kind: ItemKind::Media { asset: asset.id.clone(), media: asset.kind },
        pos: Some(command::free_spot(draft) + size * 0.5),
        size: Some(size),
        name: Some(name.to_owned()),
        wall: None,
        index: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::MediaKind;

    #[test]
    fn the_card_is_a_media_item_in_free_space_with_the_files_name() {
        let asset = ImportedAsset { id: "abc.mp4".into(), kind: MediaKind::Video, size: None, original_name: "Card.mp4".into() };
        let Command::ItemCreate(create) = media_card(&Document::default(), 7, &asset, "Card") else { panic!("an item") };
        assert_eq!((create.board, create.name.as_deref()), (7, Some("Card")));
        assert!(matches!(create.kind, ItemKind::Media { media: MediaKind::Video, .. }));
        assert_eq!(create.pos, Some(command::free_spot(&Document::default()) + asset.card_size() * 0.5));
    }
}
