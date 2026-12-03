import { useEffect, useLayoutEffect, useState } from "react";

type Mode = "system" | "light" | "dark";
// The previous key was written on every visit, including when no choice was made.
const key = "lain42_theme_mode";
const query = "(prefers-color-scheme: dark)";

function readMode(): Mode {
  try {
    const saved = localStorage.getItem(key);
    if (saved === "light" || saved === "dark") return saved;
  } catch { /* The site can run with storage disabled. */ }
  return "system";
}

export function useTheme() {
  const [mode, setMode] = useState(readMode);

  useLayoutEffect(() => {
    const media = matchMedia(query);
    const apply = () => {
      const dark = mode === "system" ? media.matches : mode === "dark";
      document.documentElement.classList.toggle("dark", dark);
      document.documentElement.style.colorScheme = dark ? "dark" : "light";
    };
    apply();
    if (mode !== "system") return;
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [mode]);

  useEffect(() => {
    const sync = (event: StorageEvent) => {
      if (event.key === key || event.key === null) setMode(readMode());
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, []);

  function select(value: string) {
    const next: Mode = value === "light" || value === "dark" ? value : "system";
    setMode(next);
    try { localStorage.setItem(key, next); } catch { /* Apply for this visit. */ }
  }

  return {mode, select};
}
