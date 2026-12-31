import { useEffect, useState } from "react";
import { version as previewVersion } from "../../package.json";
import { call, isTauri } from "./ipc";

export interface AppSettings {
  autoStartSilent: boolean;
  hideDockInBackground: boolean;
  autoStartOmininet: boolean;
  autoStartMcp: boolean;
  lastSeenVersion: string;
}

const key = "orion.settings";
const defaults: AppSettings = {
  autoStartSilent: false,
  hideDockInBackground: false,
  autoStartOmininet: false,
  autoStartMcp: false,
  lastSeenVersion: "",
};

async function load() {
  if (!isTauri()) {
    const settings: AppSettings = { ...defaults, ...JSON.parse(localStorage.getItem(key) ?? "{}") };
    return { settings, version: previewVersion };
  }
  const [settings, version] = await Promise.all([
    call<AppSettings>("settings_get"), call<string>("app_version"),
  ]);
  return { settings, version };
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
      setData({ ...data, settings });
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
