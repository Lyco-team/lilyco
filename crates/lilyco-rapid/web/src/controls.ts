import { preference, selectLanguage, subscribe, text } from "./strings";
import { access, sso } from "./sso";

// Shared native controls keep the active framework tree (and drafts) mounted.
export function installControls() {
  const toolbar = document.getElementById("preferences");
  if (!toolbar) return;
  const select = document.createElement("select");
  const system = new Option("", "system");
  const en = new Option(text("english"), "en");
  const zh = new Option(text("chinese"), "zh-CN");
  en.lang = "en";
  zh.lang = "zh-CN";
  select.append(system, en, zh);
  select.onchange = () => selectLanguage(select.value);
  const login = document.createElement("a");
  login.href = "/auth/sso/login";
  const logout = document.createElement("button");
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
    login.textContent = text("sign_in");
    logout.textContent = text("sign_out");
    if (error.textContent) error.textContent = text("network_error");
  };
  render();
  const unsubscribe = subscribe(render);
  toolbar.append(select);
  const controller = new AbortController();
  function signedOut() {
    controller.abort();
    logout.replaceWith(login);
  }
  if (sso) {
    window.addEventListener("rapid:unauthorized", signedOut);
    toolbar.append(login, error);
    void fetch("/auth/me", { signal: controller.signal }).then(response => {
      if (response.ok && !controller.signal.aborted) {
        if (access && response.headers.get("X-Rapid-Local") === "1") login.remove();
        else login.replaceWith(logout);
      }
    }).catch(() => { if (!controller.signal.aborted) error.textContent = text("network_error"); });
  }
  return () => {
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
