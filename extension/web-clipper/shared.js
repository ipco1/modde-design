// What the popup and the background script share: talking to the native host (`fc-clip-host`) and building the
// clips it takes. Loaded by popup.html, listed in the background scripts (Firefox) and imported by the service worker
// (Chromium).

const HOST_NAME = "design.modde.clipper";
const BOARD_KEY = "board";
/** Most pictures one clip of a page offers. */
const MAX_PICTURES = 40;
/** Pictures smaller than this (pixels, either side) are icons and spacers, not something to collect. */
const MIN_PICTURE_SIDE = 100;
/** Longest text taken from a selection (characters); the host refuses a note longer than 100 000. */
const MAX_SELECTION = 100000;

const extension = globalThis.browser ?? globalThis.chrome;

/** Sends one request to the host and resolves with its answer: `{ ok: true, ... }` or `{ ok: false, error }`. */
function askHost(request) {
  if (globalThis.browser) {
    return globalThis.browser.runtime.sendNativeMessage(HOST_NAME, request);
  }
  return new Promise((resolve, reject) => {
    chrome.runtime.sendNativeMessage(HOST_NAME, request, (answer) => {
      const failure = chrome.runtime.lastError;
      if (failure) {
        reject(new Error(failure.message));
      } else {
        resolve(answer);
      }
    });
  });
}

/** Whether `url` is a web address the host can fetch. */
function isWebAddress(url) {
  return typeof url === "string" && /^https?:\/\//i.test(url);
}

function pageClip(url, title) {
  return { type: "page", url, title: title || undefined };
}

function textClip(text, pageUrl, pageTitle) {
  return { type: "text", text, page_url: isWebAddress(pageUrl) ? pageUrl : undefined, page_title: pageTitle || undefined };
}

function imageClip(url, pageUrl) {
  return { type: "image", url, page_url: isWebAddress(pageUrl) ? pageUrl : undefined };
}

/** Saves `clips` to the tray of `board`. */
function saveClips(board, clips) {
  return askHost({ op: "clip", board, clips });
}

/** The board the last clip went to, or `undefined`. */
async function lastBoard() {
  const stored = await extension.storage.local.get(BOARD_KEY);
  return stored[BOARD_KEY];
}

function rememberBoard(board) {
  return extension.storage.local.set({ [BOARD_KEY]: board });
}

/** "Saved 2 to Cellar" or why not, from the host's answer to a clip. */
function describeSaved(answer, boardName) {
  if (!answer || answer.ok !== true) {
    return answer && answer.error ? answer.error : "Modde did not answer.";
  }
  const added = answer.items.length;
  const skipped = (answer.skipped || []).length;
  const saved = `Saved ${added} to ${boardName || "the tray"}`;
  return skipped > 0 ? `${saved}. ${skipped} could not be saved: ${answer.skipped[0].reason}` : saved;
}

/**
 * Runs inside the page (`scripting.executeScript`): the text selected and the pictures big enough to collect. It
 * can't use anything from this file, because only its own text is sent to the page.
 */
function collectFromPage() {
  const pictures = [];
  const seen = new Set();
  for (const image of document.images) {
    const url = image.currentSrc || image.src;
    if (!/^https?:\/\//i.test(url) || seen.has(url)) {
      continue;
    }
    if (image.naturalWidth < 100 || image.naturalHeight < 100) {
      continue;
    }
    seen.add(url);
    pictures.push({ url, width: image.naturalWidth, height: image.naturalHeight });
    if (pictures.length >= 40) {
      break;
    }
  }
  const selection = String(window.getSelection() || "").trim().slice(0, 100000);
  return { selection, pictures };
}
