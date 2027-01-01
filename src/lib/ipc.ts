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
import { BRAND } from "./brand";
import { invoke } from "@tauri-apps/api/core";

/** True when running inside the Tauri webview (not a plain browser tab). */
export const isTauri = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    throw new Error(`请在 ${BRAND.product.name} 桌面版中执行此操作。`);
  }
  return invoke<T>(cmd, args);
}

export function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export async function openExternalUrl(url: string) {
  if (isTauri()) await call("open_external_url", { url });
  else window.open(url, "_blank", "noopener,noreferrer");
}
