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
import { call, errorText, isTauri } from "./ipc";
import type { AppSettings } from "./settings";

export type UpdateChannel = "stable" | "prerelease";

interface UpdateResult {
  hasUpdate: boolean;
  currentVersion: string;
  currentCommit: string;
  channel: UpdateChannel;
  latestTag: string | null;
  latestName: string | null;
  isPrerelease: boolean;
  publishedAt: string | null;
  releaseUrl: string;
  notes: string | null;
  checkedAtMs: number;
  statusMessage: string;
}

interface State {
  checking: boolean;
  result?: UpdateResult;
  error?: string;
}

export function useUpdates(settings?: AppSettings) {
  const [state, setState] = useState<State>({ checking: false });
  const previous = useRef<UpdateChannel | undefined>(undefined);
  const request = useRef(0);
  const channel = settings?.updateChannel;
  const check = useCallback(async () => {
    if (!channel) return;
    const id = ++request.current;
    setState(old => ({ checking: true, result: old.result?.channel === channel ? old.result : undefined }));
    try {
      const result = await call<UpdateResult>("check_for_updates", { channel });
      if (id === request.current) setState({ checking: false, result });
    } catch (e) {
      if (id === request.current) setState(old => ({ ...old, checking: false, error: errorText(e) }));
    }
  }, [channel]);

  useEffect(() => {
    if (!channel || previous.current === channel) return;
    const startup = previous.current === undefined;
    previous.current = channel;
    if (!startup || (settings?.autoCheckUpdate && isTauri())) void check();
  }, [channel, settings?.autoCheckUpdate, check]);

  return { ...state, check };
}
