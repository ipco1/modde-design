// The toolbar popup: pick a board and what to save (the page, the selected text, pictures on the page), then save it
// to the board's Unsorted tray through the native host.

const SETUP_HELP =
  "Modde isn't connected to this browser yet. Run native-host/install.sh (Windows: install.ps1) from the " +
  "extension folder, then open this popup again.";

const elements = {
  project: document.getElementById("project"),
  setup: document.getElementById("setup"),
  form: document.getElementById("clip"),
  board: document.getElementById("board"),
  page: document.getElementById("page"),
  pageTitle: document.getElementById("page-title"),
  selectionRow: document.getElementById("selection-row"),
  selection: document.getElementById("selection"),
  selectionLabel: document.getElementById("selection-label"),
  picturesRow: document.getElementById("pictures-row"),
  pictures: document.getElementById("pictures"),
  save: document.getElementById("save"),
  status: document.getElementById("status"),
};

/** What this tab offers: its address and title, the selected text and the pictures. */
const offered = { tab: undefined, selection: "", pictures: [] };

function say(text, isFailure = false) {
  elements.status.textContent = text;
  elements.status.classList.toggle("failed", isFailure);
}

function showSetup(text) {
  elements.setup.textContent = text;
  elements.setup.hidden = false;
  elements.form.hidden = true;
}

/** The text a board is listed by: its path, indented by its depth. */
function boardLabel(board) {
  return `${"\u2003".repeat(board.depth)}${board.name}`;
}

async function fillBoards(boards) {
  const remembered = await lastBoard();
  elements.board.replaceChildren();
  for (const board of boards) {
    const option = document.createElement("option");
    option.value = String(board.id);
    option.textContent = boardLabel(board);
    option.dataset.name = board.name;
    elements.board.append(option);
  }
  if (boards.some((board) => board.id === remembered)) {
    elements.board.value = String(remembered);
  }
}

/** Reads the active tab. A page the browser keeps scripts out of (its own pages, the add-on store) offers only its address. */
async function readTab() {
  const [tab] = await extension.tabs.query({ active: true, currentWindow: true });
  offered.tab = tab;
  try {
    const [injection] = await extension.scripting.executeScript({ target: { tabId: tab.id }, func: collectFromPage });
    offered.selection = injection.result.selection;
    offered.pictures = injection.result.pictures;
  } catch (failure) {
    offered.selection = "";
    offered.pictures = [];
  }
}

function showOffer() {
  const { tab, selection, pictures } = offered;
  const canSavePage = isWebAddress(tab.url);
  elements.page.checked = canSavePage;
  elements.page.disabled = !canSavePage;
  elements.pageTitle.textContent = canSavePage ? tab.title || tab.url : "This page can't be saved.";
  elements.selectionRow.hidden = selection === "";
  elements.selectionLabel.textContent = `Selected text (${selection.length} characters)`;
  elements.picturesRow.hidden = pictures.length === 0;
  elements.pictures.replaceChildren();
  for (const picture of pictures) {
    const tile = document.createElement("label");
    tile.className = "picture";
    tile.title = `${picture.width} \u00d7 ${picture.height}`;
    const box = document.createElement("input");
    box.type = "checkbox";
    box.value = picture.url;
    const image = document.createElement("img");
    image.src = picture.url;
    image.alt = "";
    image.loading = "lazy";
    tile.append(box, image);
    elements.pictures.append(tile);
  }
}

/** The clips the checkboxes ask for, in the order the tray should list them: page, text, pictures. */
function chosenClips() {
  const { tab, selection } = offered;
  const clips = [];
  if (elements.page.checked && !elements.page.disabled) {
    clips.push(pageClip(tab.url, tab.title));
  }
  if (elements.selection.checked && !elements.selectionRow.hidden) {
    clips.push(textClip(selection, tab.url, tab.title));
  }
  for (const box of elements.pictures.querySelectorAll("input:checked")) {
    clips.push(imageClip(box.value, tab.url));
  }
  return clips;
}

async function save(event) {
  event.preventDefault();
  const clips = chosenClips();
  if (clips.length === 0) {
    say("Choose something to save.", true);
    return;
  }
  const selected = elements.board.selectedOptions[0];
  const board = Number(elements.board.value);
  elements.save.disabled = true;
  say("Saving\u2026");
  try {
    await rememberBoard(board);
    const answer = await saveClips(board, clips);
    say(describeSaved(answer, selected && selected.dataset.name), !(answer && answer.ok));
  } catch (failure) {
    say(failure.message, true);
  } finally {
    elements.save.disabled = false;
  }
}

async function start() {
  let hello;
  try {
    hello = await askHost({ op: "ping" });
  } catch (failure) {
    showSetup(SETUP_HELP);
    return;
  }
  if (!hello || hello.ok !== true) {
    showSetup(SETUP_HELP);
    return;
  }
  elements.project.textContent = `Project: ${hello.project}`;
  const boards = await askHost({ op: "boards" });
  if (!boards || boards.ok !== true || boards.boards.length === 0) {
    showSetup(boards && boards.error ? boards.error : "This project has no board yet. Make one in Modde first.");
    return;
  }
  await fillBoards(boards.boards);
  await readTab();
  showOffer();
  elements.form.hidden = false;
}

elements.form.addEventListener("submit", save);
start().catch((failure) => showSetup(failure.message));
