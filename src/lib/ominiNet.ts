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
import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { call, errorText, isTauri } from "./ipc";

export interface PendingTransferFile {
  id: string;
  file_name: string;
  size: number;
  file_type: string;
}

export interface PendingTransfer {
  session_id: string;
  from_alias: string;
  from_ip: string;
  from_device_model: string | null;
  files: PendingTransferFile[];
  total_size: number;
  created_at_ms: number;
}

export interface OminiNetPeer {
  fingerprint: string;
  alias: string;
  ip: string;
  port: number;
  protocol: string;
  device_model: string | null;
  device_type: string | null;
  last_seen_ms: number;
}

export interface ReceivedFileRecord {
  file_name: string;
  saved_path: string;
  size: number;
  from_alias: string;
  received_at_ms: number;
}

export interface TransferProgress {
  direction: "send" | "receive";
  peer_alias: string;
  current_file: string;
  completed_files: number;
  total_files: number;
  transferred_bytes: number;
  total_bytes: number;
  speed_bytes_per_sec: number;
  percent: number;
}

export interface OminiNetStatus {
  active_transfer: TransferProgress | null;
  running: boolean;
  local_ip: string;
  custom_name: string;
  broadcast_alias: string;
  port: number;
  protocol: string;
  save_dir: string;
  fingerprint: string;
  peers: OminiNetPeer[];
  pending: PendingTransfer[];
  received: ReceivedFileRecord[];
}

export function formatSize(bytes: number) {
  const index = Math.min(4, Math.floor(Math.log(Math.max(1, bytes)) / Math.log(1024)));
  return `${Number((bytes / 1024 ** index).toFixed(2))} ${["字节", "KB", "MB", "GB", "TB"][index]}`;
}

export function formatSpeed(bytes: number) {
  return `${formatSize(bytes)}/s`;
}

export type OminiNet = ReturnType<typeof useOminiNet>;

export function useOminiNet() {
  const [status, update] = useState<OminiNetStatus | null>(null);
  const [progress, setProgress] = useState<TransferProgress | null>();
  const progressRevision = useRef(0);
  const [early, setEarly] = useState<PendingTransfer[]>([]);
  const [syncError, setSyncError] = useState("");
  const revision = useRef(0);

  // Invalidate snapshots started before a command or incoming event.
  const setStatus = useCallback((next: React.SetStateAction<OminiNetStatus | null>) => {
    revision.current++;
    update(next);
    setSyncError("");
  }, []);

  const fetching = useRef(false);
  const refresh = useCallback(async () => {
    if (fetching.current) return;
    fetching.current = true;
    const atProgress = progressRevision.current;
    const current = revision.current;
    try {
      const next = await call<OminiNetStatus>("omininet_status");
      if (current === revision.current) {
        if (atProgress === progressRevision.current) setProgress(undefined);
        setStatus(next);
        setEarly([]);
      }
    } catch (e) {
      if (current === revision.current) setSyncError(`无法获取互传状态：${errorText(e)}`);
    } finally {
      fetching.current = false;
    }
  }, [setStatus]);

  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    const transfers = listen<TransferProgress | null>("omininet-progress", ({ payload }) => {
      if (disposed) return;
      progressRevision.current++;
      setProgress(payload);
    }).catch(() => undefined);
    const listener = listen<PendingTransfer>("omininet-incoming", ({ payload }) => {
      if (disposed) return;
      revision.current++;
      setEarly((items) => items.some(item => item.session_id === payload.session_id)
        ? items : [...items, payload]);
      void refresh();
    }).catch(() => undefined);
    // Read after registration to cover requests arriving during startup.
    void listener.then(() => { if (!disposed) void refresh(); });
    window.addEventListener("focus", refresh);
    return () => {
      disposed = true;
      revision.current++;
      void transfers.then(stop => stop?.());
      void listener.then(stop => stop?.());
      window.removeEventListener("focus", refresh);
    };
  }, [refresh]);

  const polling = status?.running !== false || early.length > 0;
  useEffect(() => {
    if (!isTauri() || !polling) return;
    const timer = window.setInterval(refresh, 2500);
    return () => window.clearInterval(timer);
  }, [polling, refresh]);

  async function respond(sessionId: string, accept: boolean) {
    await call<void>("omininet_respond_incoming", { sessionId, accept });
    const keep = (item: PendingTransfer) => item.session_id !== sessionId;
    setEarly(items => items.filter(keep));
    setStatus(prev => prev && { ...prev, pending: prev.pending.filter(keep) });
  }

  const requests = new Map<string, PendingTransfer>();
  for (const item of [...(status?.pending ?? []), ...early]) requests.set(item.session_id, item);
  const pending = [...requests.values()].sort((a, b) => a.created_at_ms - b.created_at_ms);
  // An explicit null event supersedes the previous snapshot until the next refresh.
  const activeTransfer = status?.running === false ? null
    : progress === undefined ? status?.active_transfer ?? null : progress;
  return { activeTransfer, status, setStatus, syncError, pending, respond };
}
