const { core: { invoke }, dialog: { open }, webview: { getCurrentWebview } } = window.__TAURI__;
const byId = (id) => document.getElementById(id);

const pick = byId("pick");
const run = byId("run");
const language = byId("language");
const commands = byId("commands");
const table = byId("book");
const rawbox = byId("rawbox");
const output = byId("output");
const state = { path: null, command: null, busy: "" };
const languageKey = "lilyco-office-language";
let messages;
let locale;
let status = "";
let lastResult;

const t = (key) => messages?.[locale]?.[key] ?? key;

function savedLanguageMode() {
  try {
    const saved = localStorage.getItem(languageKey);
    if (saved === "en" || saved === "zh-CN") return saved;
  } catch {
    // A WebView may disable persistent storage.
  }
  return "system";
}

function browserLocale() {
  for (const tag of [...navigator.languages, navigator.language]) {
    const primary = tag.toLowerCase().split("-")[0];
    if (primary === "zh") return "zh-CN";
    if (primary === "en") return "en";
  }
  return "en";
}

function applyLanguageMode() {
  setLocale(language.value === "system" ? browserLocale() : language.value);
}

function syncControls() {
  pick.disabled = !messages || Boolean(state.busy);
  run.disabled = !state.path || !state.command || Boolean(state.busy);
  run.setAttribute("aria-busy", String(state.busy === "run"));
  for (const button of commands.querySelectorAll("button")) {
    button.disabled = Boolean(state.busy);
    button.setAttribute("aria-pressed", String(button.dataset.command === state.command));
  }
  byId("run-label").textContent = t(state.busy === "run" ? "run_busy" : "run");
  byId("state").textContent = status ? t(status) : "";
}

function setLocale(next) {
  locale = next;
  document.documentElement.lang = next;
  for (const node of document.querySelectorAll("[data-i18n]")) {
    node.textContent = t(node.dataset.i18n);
  }
  for (const button of commands.querySelectorAll("button")) {
    button.textContent = t(button.dataset.command);
  }
  language.setAttribute("aria-label", t("language"));
  if (lastResult !== undefined) renderBook(lastResult);
  syncControls();
}

function resetOutput() {
  lastResult = undefined;
  byId("empty").hidden = false;
  byId("failure").textContent = "";
  table.hidden = true;
  rawbox.hidden = true;
  rawbox.open = false;
  status = "";
}

function setFile(path) {
  if (path === state.path) return;
  state.path = path;
  const picked = byId("picked");
  const filename = document.createElement("strong");
  const location = document.createElement("small");
  filename.textContent = path.split(/[\\/]/).pop();
  location.textContent = path;
  picked.replaceChildren(filename, location);
  resetOutput();
  syncControls();
}

function cell(value) {
  if (value === null) return t("null");
  if (typeof value === "string") return value || t("empty");
  return JSON.stringify(value, null, 1);
}

function renderBook(json) {
  const entries = json && typeof json === "object" && !Array.isArray(json)
    ? Object.entries(json)
    : [[t("result"), json]];
  const rows = document.createDocumentFragment();
  for (const [key, value] of entries) {
    const row = document.createElement("tr");
    const label = document.createElement("th");
    const data = document.createElement("td");
    label.scope = "row";
    label.textContent = key;
    data.textContent = cell(value);
    row.append(label, data);
    rows.append(row);
  }
  table.tBodies[0].replaceChildren(rows);
  byId("empty").hidden = true;
  table.hidden = false;
  rawbox.hidden = false;
  byId("raw").textContent = JSON.stringify(json, null, 2);
}

function addCommand({ name }) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "chip";
  button.dataset.command = name;
  button.addEventListener("click", () => {
    if (state.busy || state.command === name) return;
    state.command = name;
    resetOutput();
    syncControls();
  });
  commands.append(button);
}

function showError(error) {
  status = "output_error";
  byId("failure").textContent = String(error);
  syncControls();
}

pick.addEventListener("click", async () => {
  if (state.busy) return;
  state.busy = "pick";
  syncControls();
  try {
    const path = await open({
      multiple: false,
      title: t("pick_title"),
      filters: [
        { name: t("office_files"), extensions: [
          "docx", "docm", "dotx", "odt", "rtf", "doc",
          "xlsx", "xlsm", "ods", "xls", "csv", "pptx", "odp", "ppt", "pdf",
        ] },
        { name: t("all_files"), extensions: ["*"] },
      ],
    });
    if (typeof path === "string") setFile(path);
  } catch (error) {
    showError(error);
  } finally {
    state.busy = "";
    syncControls();
    if (document.activeElement === document.body) pick.focus();
  }
});

run.addEventListener("click", async () => {
  if (!state.path || !state.command || state.busy) return;
  resetOutput();
  state.busy = "run";
  status = "run_busy";
  byId("empty").hidden = true;
  syncControls();
  try {
    lastResult = await invoke("office_run", { command: state.command, path: state.path });
    renderBook(lastResult);
    status = "run_done";
  } catch (error) {
    showError(error);
  } finally {
    state.busy = "";
    syncControls();
    if (document.activeElement === document.body) output.focus();
  }
});

language.addEventListener("change", () => {
  applyLanguageMode();
  try {
    localStorage.setItem(languageKey, language.value);
  } catch {
    // Locale remains active in this window.
  }
});
window.addEventListener("languagechange", () => {
  if (messages && language.value === "system") applyLanguageMode();
});

window.addEventListener("keydown", (event) => {
  if (event.defaultPrevented || event.isComposing || event.repeat || event.shiftKey ||
      event.altKey || event.ctrlKey === event.metaKey) return;
  const action = event.key === "Enter" ? run : event.key.toLowerCase() === "o" ? pick : null;
  if (!action) return;
  event.preventDefault();
  action.click();
});

function handleDrop({ payload }) {
  const hovering = !state.busy && (payload.type === "enter" || payload.type === "over");
  byId("dropzone").toggleAttribute("data-dragging", hovering);
  byId("drop").textContent = t(hovering ? "drop_active" : "drop");
  if (payload.type !== "drop" || state.busy) return;
  if (payload.paths.length === 1) setFile(payload.paths[0]);
  else showError(t("drop_single"));
}

async function initialize() {
  const [translations, catalog] = await Promise.all([invoke("office_messages"), invoke("office_commands")]);
  messages = translations;
  catalog.forEach(addCommand);
  language.value = savedLanguageMode();
  applyLanguageMode();
  language.hidden = false;
  if (navigator.userAgent.includes("Macintosh")) {
    byId("pick-key").textContent = "⌘O";
    byId("run-key").textContent = "⌘↵";
  }
  await getCurrentWebview().onDragDropEvent(handleDrop);
}

initialize().catch(showError);
