/*
 * Copyright (c) 2026-2027 iCerya
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
import type { AppSettings } from "./settings";
import { call, isTauri } from "./ipc";

type Appearance = Pick<AppSettings, "codeBlockDarkMode" | "codeFontMode" | "codeFontCustom">;
const system = 'ui-monospace, "SF Mono", Menlo, "Cascadia Mono", Consolas, "Liberation Mono", monospace';
const key = "orion.codeAppearance";

export function resolveCodeAppearance(settings: Partial<Appearance>) {
  const { codeFontMode = "builtin", codeFontCustom = "", codeBlockDarkMode = false } = settings;
  const name = codeFontMode === "custom" ? codeFontCustom.trim()
    : codeFontMode === "system" ? "" : "Maple Mono CN";
  return {
    fontFamily: name ? `${JSON.stringify(name)}, ${system}` : system,
    darkMode: codeBlockDarkMode,
  };
}

export function applyCodeAppearance(settings: Partial<Appearance>) {
  const { fontFamily, darkMode } = resolveCodeAppearance(settings);
  const root = document.documentElement;
  root.style.setProperty("--code-font", fontFamily);
  root.toggleAttribute("data-code-dark", darkMode);
}

export function publishCodeAppearance({ codeFontMode, codeFontCustom, codeBlockDarkMode }: Appearance) {
  const appearance = { codeFontMode, codeFontCustom, codeBlockDarkMode };
  applyCodeAppearance(appearance);
  localStorage.setItem(key, JSON.stringify(appearance));
}

export function initCodeAppearance() {
  let updated = false;
  function sync(event: StorageEvent) {
    if (event.key === key && event.newValue) {
      updated = true;
      applyCodeAppearance(JSON.parse(event.newValue));
    }
  }
  window.addEventListener("storage", sync);
  import.meta.hot?.dispose(() => window.removeEventListener("storage", sync));
  applyCodeAppearance({});
  if (isTauri()) {
    void call<AppSettings>("settings_get").then(settings => {
      if (!updated) applyCodeAppearance(settings);
    }).catch(() => {}); // Keep defaults if settings are unavailable.
  } else {
    applyCodeAppearance(JSON.parse(localStorage.getItem("orion.settings") ?? "{}"));
  }
}
