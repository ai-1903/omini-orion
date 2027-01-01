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
import { useEffect, useState } from "react";
export const API_BASE = "http://127.0.0.1:9501/api/chatnet/v1";
export type Model = {
  id: string;
  modelId: string;
  displayName: string;
  enabled: boolean;
  providerId: string;
};
export type Provider = {
  id: string;
  name: string;
  protocol: string;
  baseUrl: string;
  apiKeyPreview: string;
  syncToDevices: boolean;
  enabled: boolean;
  models: Model[];
};
export const asset = (path: string) => new URL(path, API_BASE).href;
export async function api<T = void>(path: string, method = "GET", body?: unknown): Promise<T> {
  const response = await fetch(API_BASE + path, {
    method,
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: JSON.stringify(body),
    cache: "no-store",
  });
  const raw = await response.text();
  if (!response.ok) {
    let detail = raw;
    try {
      const data = JSON.parse(raw);
      detail = data.error || data.message || raw;
    } catch {}
    throw new Error(
      /[一-龥]/.test(detail) ? detail : `请求失败（${response.status}），请检查中枢和请求参数。`,
    );
  }
  return (raw ? JSON.parse(raw) : undefined) as T;
}
export function explain(e: unknown) {
  return e instanceof Error && /[一-龥]/.test(e.message)
    ? e.message
    : "无法完成请求，请检查聊天中枢是否已启动。";
}
export function useAction() {
  const [busy, setBusy] = useState(false),
    [error, setError] = useState("");
  async function run(action: () => Promise<unknown>) {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      await action();
    } catch (e) {
      setError(explain(e));
    } finally {
      setBusy(false);
    }
  }
  return { busy, error, run };
}
export function useResource<T>(path: string) {
  const [result, set] = useState<{ path: string; data?: T; error?: string }>({ path: "" });
  const [revision, bump] = useState(0);
  useEffect(() => {
    if (!path) return;
    let current = true;
    api<T>(path).then(
      (data) => {
        if (current) set({ path, data });
      },
      (e) => {
        if (current)
          set((prev) => ({ path, data: prev.path === path ? prev.data : undefined, error: explain(e) }));
      },
    );
    return () => {
      current = false;
    };
  }, [path, revision]);
  return { ...(result.path === path ? result : {}), reload: () => bump((n) => n + 1) };
}
export async function upload<T = { url: string }>(path: string, file: File) {
  const dataUrl = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error("文件读取失败。"));
    reader.readAsDataURL(file);
  });
  return api<T>(
    path,
    "POST",
    path === "/attachments" ? { dataUrl, name: file.name, mimeType: file.type } : { dataUrl },
  );
}
