// The right-click menu: "Save to Modde" for a page, a link, a picture or the selected text. It saves to the board
// the popup last used; the popup (the toolbar button) is where a board is picked.

if (typeof importScripts === "function") {
  importScripts("shared.js");
}

/** How long the toolbar button shows how a save went (milliseconds). */
const BADGE_MILLISECONDS = 3000;

const MENU_ITEMS = [
  { id: "clip-page", title: "Save page to Modde", contexts: ["page"] },
  { id: "clip-link", title: "Save link to Modde", contexts: ["link"] },
  { id: "clip-image", title: "Save picture to Modde", contexts: ["image"] },
  { id: "clip-selection", title: "Save selection to Modde", contexts: ["selection"] },
];

extension.runtime.onInstalled.addListener(() => {
  extension.contextMenus.removeAll(() => {
    for (const item of MENU_ITEMS) {
      extension.contextMenus.create(item);
    }
  });
});

/** The clip a menu click means. */
function clipFor(info, tab) {
  switch (info.menuItemId) {
    case "clip-page":
      return pageClip(tab.url, tab.title);
    case "clip-link":
      return pageClip(info.linkUrl, info.selectionText);
    case "clip-image":
      return imageClip(info.srcUrl, info.pageUrl || tab.url);
    case "clip-selection":
      return textClip(info.selectionText, info.pageUrl || tab.url, tab.title);
    default:
      return undefined;
  }
}

/** Shows `text` on the toolbar button for a moment, with `title` as what it says when hovered. */
function flash(text, title) {
  extension.action.setBadgeText({ text });
  extension.action.setTitle({ title });
  setTimeout(() => {
    extension.action.setBadgeText({ text: "" });
    extension.action.setTitle({ title: "Save to Modde" });
  }, BADGE_MILLISECONDS);
}

extension.contextMenus.onClicked.addListener(async (info, tab) => {
  const clip = clipFor(info, tab || {});
  if (!clip) {
    return;
  }
  const board = await lastBoard();
  if (board === undefined) {
    flash("!", "Pick a board first: click the Modde button.");
    return;
  }
  try {
    const answer = await saveClips(board, [clip]);
    flash(answer && answer.ok ? "OK" : "!", describeSaved(answer));
  } catch (failure) {
    flash("!", failure.message);
  }
});
