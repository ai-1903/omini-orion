import { invoke } from "@tauri-apps/api/core";

/** True when running inside the Tauri webview (not a plain browser tab). */
export const isTauri = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    throw new Error("This action needs the Omini ORION desktop app (Tauri runtime).");
  }
  return invoke<T>(cmd, args);
}

export function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}
