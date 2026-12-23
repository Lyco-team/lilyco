import { parse } from "smol-toml";
import english from "./strings.toml?raw";
import chinese from "./strings.zh-CN.toml?raw";
import type { MessageKey } from "./message-keys";
import { observe } from "./reactivity";

const catalogs = { en: parse(english), "zh-CN": parse(chinese) };
const storageKey = "lyco.language";
const legacyStorageKey = "rapid.language";
const listeners = new Set<() => void>();
export function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

function saved() {
  try {
    return localStorage.getItem(storageKey) ?? localStorage.getItem(legacyStorageKey);
  } catch { return null; }
}
function normalize(value: string | null): keyof typeof catalogs | "system" {
  return value === "zh-CN" || value === "en" ? value : "system";
}
export let preference = normalize(saved());
function detect(): keyof typeof catalogs {
  return preference === "system" ? (/^zh\b/i.test(navigator.language) ? "zh-CN" : "en") : preference;
}
let locale = detect();
const track = observe(subscribe);
export function language() {
  track();
  return locale;
}
let project = "";
export function setProject(name: string) {
  project = name;
  document.title = (name ? name + " · " : "") + text("studio");
}
function update() {
  locale = detect();
  document.documentElement.lang = locale;
  setProject(project);
  for (const listener of listeners) listener();
}
export function selectLanguage(value: string) {
  preference = normalize(value);
  try {
    localStorage.setItem(storageKey, preference);
    localStorage.setItem(legacyStorageKey, preference);
  } catch { /* In-memory preference. */ }
  update();
}
export function text(key: MessageKey): string {
  const messages = catalogs[language()];
  const value = messages[key];
  if (!Object.hasOwn(messages, key) || typeof value !== "string" || !value.trim()) {
    throw Error(`Missing translation: ${locale}.${key}`);
  }
  return value;
}

// API identifiers are data. Translate known names, preserve unfamiliar ones.
export function resourceLabel(name: string): string | undefined {
  const value = catalogs[language()]["label_" + name];
  return typeof value === "string" ? value : undefined;
}
window.addEventListener("languagechange", update);
update();
