import { preference, selectLanguage, subscribe, text } from "./strings";
import { access, sso } from "./sso";

type ThemeMode = "system" | "light" | "dark";
const THEME_KEY = "lyco.mode";

function readTheme(): ThemeMode {
  try {
    const raw = localStorage.getItem(THEME_KEY);
    return raw === "light" || raw === "dark" ? raw : "system";
  } catch {
    return "system";
  }
}

function applyTheme(mode: ThemeMode) {
  const root = document.documentElement;
  if (mode === "light" || mode === "dark") {
    root.dataset.lycoMode = mode;
    root.style.colorScheme = mode;
  } else {
    delete root.dataset.lycoMode;
    root.style.colorScheme = "light dark";
  }
}

function nextTheme(mode: ThemeMode): ThemeMode {
  return mode === "system" ? "light" : mode === "light" ? "dark" : "system";
}

function nextLanguage(current: string): string {
  return current === "system" ? "zh-CN" : current === "zh-CN" ? "en" : "system";
}

function isEditable(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
}

// Shared native controls keep the active framework tree (and drafts) mounted.
export function installControls() {
  const toolbar = document.getElementById("preferences");
  if (!toolbar) return;

  let theme: ThemeMode = readTheme();
  applyTheme(theme);

  const select = document.createElement("select");
  const system = new Option("", "system");
  const en = new Option(text("english"), "en");
  const zh = new Option(text("chinese"), "zh-CN");
  en.lang = "en";
  zh.lang = "zh-CN";
  select.append(system, en, zh);
  select.onchange = () => selectLanguage(select.value);

  const themeBtn = document.createElement("button");
  themeBtn.type = "button";
  themeBtn.className = "pref-theme";

  const cycleTheme = () => {
    theme = nextTheme(theme);
    try { localStorage.setItem(THEME_KEY, theme); } catch { /* In-memory preference. */ }
    applyTheme(theme);
    render();
  };
  themeBtn.onclick = cycleTheme;

  const accountBadge = document.createElement("span");
  accountBadge.className = "pref-account";

  const login = document.createElement("a");
  login.href = "/auth/sso/login";

  const logout = document.createElement("button");
  logout.type = "button";

  const error = document.createElement("span");
  error.setAttribute("role", "alert");

  logout.onclick = async () => {
    logout.disabled = true;
    if (access) { location.assign("/cdn-cgi/access/logout"); return; }
    try {
      const response = await fetch("/auth/logout", { method: "POST" });
      if (!response.ok && response.status !== 401) throw Error();
      location.reload();
    } catch {
      logout.disabled = false;
      error.textContent = text("network_error");
    }
  };

  const render = () => {
    select.setAttribute("aria-label", text("language"));
    system.text = text("system");
    select.value = preference;
    const themeKey = theme === "light" ? "theme_light" : theme === "dark" ? "theme_dark" : "theme_system";
    themeBtn.textContent = text(themeKey);
    themeBtn.setAttribute("aria-label", text("appearance") + ": " + text(themeKey));
    login.textContent = text("sign_in");
    logout.textContent = text("sign_out");
    if (error.textContent) error.textContent = text("network_error");
  };
  render();

  const unsubscribe = subscribe(render);
  toolbar.append(select, themeBtn);

  const onKeyDown = (event: KeyboardEvent) => {
    const mod = event.ctrlKey || event.metaKey;
    const key = event.key.toLowerCase();
    if (mod && !event.altKey && !event.shiftKey && key === "k") {
      const box = document.querySelector<HTMLInputElement>('input[type="search"], [role="searchbox"]');
      if (box) {
        event.preventDefault();
        box.focus();
        box.select();
      }
      return;
    }
    if (mod && event.shiftKey && !event.altKey && key === "d") {
      event.preventDefault();
      cycleTheme();
      return;
    }
    if (mod && event.shiftKey && !event.altKey && key === "l") {
      event.preventDefault();
      selectLanguage(nextLanguage(preference));
      return;
    }
    if (!mod && event.altKey && !isEditable(event.target)) {
      if (key === "1") {
        event.preventDefault();
        window.location.hash = "workspace";
      } else if (key === "2") {
        event.preventDefault();
        window.location.hash = "api";
      }
    }
  };
  window.addEventListener("keydown", onKeyDown);

  const controller = new AbortController();
  function signedOut() {
    controller.abort();
    accountBadge.remove();
    logout.replaceWith(login);
  }
  if (sso) {
    window.addEventListener("rapid:unauthorized", signedOut);
    toolbar.append(login, error);
    void fetch("/auth/me", { signal: controller.signal }).then(async response => {
      if (response.ok && !controller.signal.aborted) {
        if (access && response.headers.get("X-Rapid-Local") === "1") {
          login.remove();
          return;
        }
        try {
          const data = await response.json() as { username?: string; name?: string; email?: string; subject?: string };
          const label = data.name || data.username || data.email;
          if (label) {
            accountBadge.textContent = label;
            toolbar.insertBefore(accountBadge, login);
          }
        } catch { /* Optional profile display. */ }
        login.replaceWith(logout);
      }
    }).catch(() => { if (!controller.signal.aborted) error.textContent = text("network_error"); });
  }
  return () => {
    window.removeEventListener("keydown", onKeyDown);
    window.removeEventListener("rapid:unauthorized", signedOut);
    unsubscribe();
    controller.abort();
    toolbar.replaceChildren();
  };
}

export function skip(event: { preventDefault(): void }) {
  event.preventDefault();
  document.getElementById("main")?.focus();
}
