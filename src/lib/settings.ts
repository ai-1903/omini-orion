import { useEffect, useState } from "react";
import { version as previewVersion } from "../../package.json";
import { call, isTauri } from "./ipc";
import type { UpdateChannel } from "./updater";
import type { DownloadSettings } from "./downloader";

export type SettingsSection = "general" | "startup" | "downloader" | "update" | "about";

export function settingsSection(value: unknown): SettingsSection {
  return value === "startup" || value === "downloader" || value === "update" || value === "about" ? value : "general";
}

export interface AppSettings {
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
  return { ...defaults, ...settings, updateChannel: settings.updateChannel === "prerelease" ? "prerelease" : "stable", downloader: { ...defaults.downloader, ...settings.downloader } };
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

  async function save(change: Partial<AppSettings>) {
    if (!data || saving) return false;
    setSaving(true);
    setError("");
    try {
      let settings = { ...data.settings, ...change };
      if (isTauri()) settings = await call<AppSettings>("settings_update", { settings });
      else localStorage.setItem(key, JSON.stringify(settings));
      setData({ ...data, settings: normalize(settings) });
      return true;
    } catch {
      setError("设置未能保存，请重试。");
      return false;
    } finally {
      setSaving(false);
    }
  }

  return { data, saving, error, save, retry: () => setAttempt(n => n + 1) };
}
