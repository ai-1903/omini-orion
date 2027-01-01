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
import { useEffect, useRef, useState } from "react";
import { version as previewVersion } from "../../package.json";
import { call, isTauri } from "./ipc";
import { publishCodeAppearance } from "./codeAppearance";
import type { UpdateChannel } from "./updater";
import type { DownloadSettings } from "./downloader";

export type SettingsSection = "general" | "appearance" | "file" | "startup" | "downloader" | "update" | "about";

export function settingsSection(value: unknown): SettingsSection {
  return value === "appearance" || value === "file" || value === "startup" || value === "downloader" || value === "update" || value === "about" ? value : "general";
}

export interface AppSettings {
  lanWorkbenchEnabled: boolean;
  lanWorkbenchPort: number;
  codeBlockDarkMode: boolean;
  codeFontMode: "builtin" | "system" | "custom";
  codeFontCustom: string;
  fileCompareAddedSide: "right" | "left";
  autoCheckUpdate: boolean;
  updateChannel: UpdateChannel;
  downloader: DownloadSettings;
  autoStartSilent: boolean;
  hideDockInBackground: boolean;
  autoStartOmininet: boolean;
  autoStartChatnet: boolean;
  autoStartMcp: boolean;
  lastSeenVersion: string;
}

const key = "orion.settings";
const defaults: AppSettings = {
  lanWorkbenchEnabled: false,
  lanWorkbenchPort: 9008,
  codeBlockDarkMode: false,
  codeFontMode: "builtin",
  codeFontCustom: "",
  fileCompareAddedSide: "right",
  autoCheckUpdate: true,
  updateChannel: "stable",
  downloader: {
    defaultDir: "", askDirEachTime: false, maxConcurrentDownloads: 5,
    maxConnectionPerServer: 16, split: 16, maxOverallDownloadLimit: "0",
    maxOverallUploadLimit: "0", continueDownload: true, autoRename: true,
    rpcPort: 16800, aria2Path: "", userAgent: "", proxy: "",
  },
  autoStartSilent: false,
  hideDockInBackground: false,
  autoStartOmininet: false,
  autoStartChatnet: false,
  autoStartMcp: false,
  lastSeenVersion: "",
};

function normalize(settings: AppSettings): AppSettings {
  return { ...defaults, ...settings, fileCompareAddedSide: settings.fileCompareAddedSide === "left" ? "left" : "right",
    updateChannel: settings.updateChannel === "prerelease" ? "prerelease" : "stable", downloader: { ...defaults.downloader, ...settings.downloader } };
}

async function load() {
  if (!isTauri()) {
    const settings: AppSettings = { ...defaults, ...JSON.parse(localStorage.getItem(key) ?? "{}") };
    return { settings: normalize(settings), version: previewVersion, commit: "UNKNOWN" };
  }
  const [settings, version, commit] = await Promise.all([
    call<AppSettings>("settings_get"), call<string>("app_version"), call<string>("app_commit"),
  ]);
  return { settings: normalize(settings), version, commit };
}

export function useSettings() {
  const [data, setData] = useState<Awaited<ReturnType<typeof load>>>();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let active = true;
    setError("");
    load().then(result => {
      if (active) setData(result);
    }).catch(() => {
      if (active) setError("无法读取设置，请重试。");
    });
    return () => { active = false; };
  }, [attempt]);

  // Serialize writes so fast typing cannot lose edits or reorder disk updates.
  const pending = useRef(Promise.resolve());
  const latest = useRef<AppSettings | undefined>(undefined);
  async function save(change: Partial<AppSettings>) {
    if (!data) return false;
    const settings = normalize({ ...(latest.current ?? data.settings), ...change });
    latest.current = settings;
    if (change.codeFontCustom !== undefined) setData({ ...data, settings });
    setSaving(true);
    setError("");
    const write = pending.current.then(async () => {
      if (isTauri()) await call<AppSettings>("settings_update", { settings });
      else localStorage.setItem(key, JSON.stringify(settings));
      publishCodeAppearance(settings);
    });
    pending.current = write.catch(() => {});
    try {
      await write;
      if (latest.current === settings) setData({ ...data, settings });
      return true;
    } catch {
      if (latest.current === settings) setError("设置未能保存，请重试。");
      return false;
    } finally {
      if (latest.current === settings) {
        latest.current = undefined;
        setSaving(false);
      }
    }
  }

  return { data, saving, error, save, retry: () => setAttempt(n => n + 1) };
}
