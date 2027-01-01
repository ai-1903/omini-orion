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
import { useState } from "react";
import { Badge, Button, Caption1, Card, Field, Input, Subtitle1, Switch, Text, makeStyles, tokens } from "@fluentui/react-components";
import type { DownloadSettings } from "../lib/downloader";
import type { AppSettings } from "../lib/settings";
import { PageEnter } from "./Motion";
import PathPickerField from "./PathPickerField";

const useStyles = makeStyles({
  form: { display: "grid", gap: "16px", gridTemplateColumns: "minmax(0, 1fr)" },
  group: { gap: "14px", padding: "clamp(14px, 3vw, 24px)" },
  grid: { display: "grid", gap: "14px", gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 180px), 1fr))" },
  actions: { display: "flex", gap: "12px", alignItems: "center", flexWrap: "wrap" },
});

interface Props {
  settings: DownloadSettings;
  saving: boolean;
  error: string;
  save: (change: Partial<AppSettings>) => Promise<boolean>;
}

export default function DownloadPreferences({ settings, saving, error, save }: Props) {
  const styles = useStyles();
  const [draft, setDraft] = useState(settings);
  const [saved, setSaved] = useState(false);

  function change(patch: Partial<DownloadSettings>) {
    setSaved(false);
    setDraft(current => ({ ...current, ...patch }));
  }

  function numeric(key: "maxConcurrentDownloads" | "maxConnectionPerServer" | "split" | "rpcPort", label: string, max: number) {
    return (
      <Field label={label} hint={`1–${max}`}>
        <Input type="number" required min={1} max={max} disabled={saving}
          value={Number.isNaN(draft[key]) ? "" : String(draft[key])}
          onChange={e => change({ [key]: e.target.valueAsNumber })} />
      </Field>
    );
  }

  function toggle(key: "askDirEachTime" | "continueDownload" | "autoRename", label: string) {
    return <Switch label={label} disabled={saving} checked={draft[key]} onChange={(_, d) => change({ [key]: d.checked })} />;
  }

  function field(key: "maxOverallDownloadLimit" | "maxOverallUploadLimit" | "proxy" | "userAgent", label: string, placeholder: string) {
    return (
      <Field label={label}>
        <Input disabled={saving} placeholder={placeholder} value={draft[key]}
          pattern={key.endsWith("Limit") ? "[0-9]+[kKmM]?" : undefined}
          onChange={(_, d) => change({ [key]: d.value })} />
      </Field>
    );
  }

  return (
    <form className={styles.form} onSubmit={async e => {
      e.preventDefault();
      const downloader = {
        ...draft, defaultDir: draft.defaultDir.trim(), aria2Path: draft.aria2Path.trim(),
        userAgent: draft.userAgent.trim(), proxy: draft.proxy.trim(),
        maxOverallDownloadLimit: draft.maxOverallDownloadLimit.toUpperCase() || "0",
        maxOverallUploadLimit: draft.maxOverallUploadLimit.toUpperCase() || "0",
      };
      if (await save({ downloader })) {
        setDraft(downloader);
        setSaved(true);
      }
    }}>
      <Card className={styles.group}>
        <Subtitle1>下载目录</Subtitle1>
        <PathPickerField mode="folder" label="默认下载地址" placeholder="留空则使用系统下载目录"
          disabled={saving} value={draft.defaultDir} onChange={defaultDir => change({ defaultDir })} />
        {toggle("askDirEachTime", "每次新建任务时询问下载地址")}
      </Card>
      <Card className={styles.group}>
        <Subtitle1>连接与速度</Subtitle1>
        <div className={styles.grid}>
          {numeric("maxConcurrentDownloads", "最大同时下载任务数", 16)}
          {numeric("maxConnectionPerServer", "单服务器最大连接数", 16)}
          {numeric("split", "单任务分片数", 64)}
        </div>
        <div className={styles.grid}>
          {field("maxOverallDownloadLimit", "全局下载限速", "0 表示不限速，如 10M / 500K")}
          {field("maxOverallUploadLimit", "全局上传限速", "0 表示不限速，如 2M")}
        </div>
        {toggle("continueDownload", "断点续传")}
        {toggle("autoRename", "重名文件自动重命名")}
      </Card>
      <Card className={styles.group}>
        <Subtitle1>引擎与网络</Subtitle1>
        <Caption1>修改引擎路径或监听端口后，请重启下载引擎使设置生效。</Caption1>
        <PathPickerField mode="file" label="aria2c 可执行文件路径" placeholder="留空则自动探测系统 aria2c"
          disabled={saving} value={draft.aria2Path} onChange={aria2Path => change({ aria2Path })} />
        {numeric("rpcPort", "RPC 监听端口", 65535)}
        {field("proxy", "代理服务器", "例如 http://127.0.0.1:7890，留空直连")}
        {field("userAgent", "自定义 User-Agent", "留空使用默认")}
      </Card>
      <div className={styles.actions}>
        <Button type="submit" appearance="primary" disabled={saving}>保存设置</Button>
        {saved && <PageEnter><span role="status"><Badge appearance="tint" color="success">已保存</Badge></span></PageEnter>}
        {error && <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>{error}</Text>}
      </div>
    </form>
  );
}
