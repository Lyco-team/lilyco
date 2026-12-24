import { useSyncExternalStore } from "react";
import { ConfigProvider, theme } from "antd";
import en from "antd/locale/en_US";
import zh from "antd/locale/zh_CN";
import { language, subscribe } from "@/strings";
import { App as Studio } from "./Studio";

const dark = matchMedia("(prefers-color-scheme: dark)");
function watch(listener: () => void) {
  dark.addEventListener("change", listener);
  return () => dark.removeEventListener("change", listener);
}

export function App() {
  const locale = useSyncExternalStore(subscribe, language);
  const night = useSyncExternalStore(watch, () => dark.matches);
  return <ConfigProvider locale={locale === "en" ? en : zh}
    theme={{ algorithm: night ? theme.darkAlgorithm : theme.defaultAlgorithm,
      token: { controlHeight: 44, colorPrimary: "#5c36ca" } }}>
    <Studio />
  </ConfigProvider>;
}
