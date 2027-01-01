import "./styles/codeFont.css";
import { initCodeAppearance } from "./lib/codeAppearance";
import React from "react";
import ReactDOM from "react-dom/client";
import { FluentProvider, webLightTheme } from "@fluentui/react-components";
import { isTauri } from "@tauri-apps/api/core";

initCodeAppearance();
const params = new URLSearchParams(window.location.search);
const DiffWindowView = React.lazy(() => import("./apps/chat-network/DiffWindowView"));
const OminiChatApp = React.lazy(() => import("./apps/chat-network/OminiChatApp"));
const Editor = React.lazy(() => import("./apps/file-compare/OminiEditorWindow"));
const LanShare = React.lazy(() => import("./apps/file-compare/LanShareLiveWindow"));
const App = React.lazy(() => import("./App"));

document.documentElement.lang = "zh-CN";

if (isTauri()) {
  const controller = new AbortController();
  const { signal } = controller;
  const selectable = 'input, textarea, code, pre, [contenteditable="true"], [data-selectable="true"]';

  window.addEventListener("keydown", (event) => {
    const key = event.key.toLowerCase();
    const shortcut = event.metaKey || event.ctrlKey;
    const find = key === "f" && !(document.activeElement instanceof HTMLTextAreaElement);
    if (event.key === "F5" || (shortcut && (find || ["r", "p", "+", "=", "-", "_", "0"].includes(key)))) {
      event.preventDefault();
    }
  }, { signal });

  window.addEventListener("wheel", (event) => {
    if (event.ctrlKey) event.preventDefault();
  }, { passive: false, signal });

  window.addEventListener("contextmenu", (event) => {
    if (event.target instanceof Element && event.target.closest(selectable)) return;
    if (!window.getSelection()?.toString()) event.preventDefault();
  }, { signal });

  import.meta.hot?.dispose(() => controller.abort());
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <FluentProvider theme={webLightTheme} style={{ minHeight: "100vh" }}>
      <React.Suspense fallback={null}>
        {params.get("window") === "chatnet-diff"
          ? <DiffWindowView versionId={params.get("versionId") ?? ""} />
          : params.get("window") === "omini-chat" ? <OminiChatApp />
          : params.get("window") === "chatnet-console" ? <OminiChatApp initialView="console" />
          : params.get("window") === "omini-editor" ? <Editor path={params.get("path") ?? ""} />
          : params.get("window") === "lan-share-live" ? <LanShare sessionId={params.get("session") ?? ""} />
          : <App />}
      </React.Suspense>
    </FluentProvider>
  </React.StrictMode>,
);
