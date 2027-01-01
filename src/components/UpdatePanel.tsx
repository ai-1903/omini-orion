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
import {
  Badge, Button, Caption1, Divider, Dropdown, Field, Option, Spinner, Subtitle1,
  Switch, Text, Title3, makeStyles, tokens,
} from "@fluentui/react-components";
import {
  ArrowDownloadFilled, ArrowSyncRegular, CheckmarkCircleFilled, ErrorCircleFilled,
} from "@fluentui/react-icons";
import { openExternalUrl } from "../lib/ipc";
import type { AppSettings } from "../lib/settings";
import type { useUpdates } from "../lib/updater";

export interface UpdateProps {
  version: string;
  commit: string;
  settings: AppSettings;
  saving: boolean;
  error: string;
  save: (change: Partial<AppSettings>) => Promise<boolean>;
  updates: ReturnType<typeof useUpdates>;
}

const labels = { stable: "稳定版（Release）", prerelease: "预览通道（Pre-release）" };
const styles = makeStyles({
  panel: {
    display: "flex", flexDirection: "column", alignItems: "flex-start", gap: "20px",
    padding: "clamp(12px, 3vw, 28px)", overflowWrap: "anywhere", maxWidth: "720px",
  },
  hero: { display: "flex", gap: "14px", alignItems: "flex-start" },
  icon: { width: "44px", flexShrink: 0, fontSize: "44px", lineHeight: "44px" },
  details: { display: "grid", gap: "6px", minWidth: 0 },
  release: { display: "grid", justifyItems: "start", gap: "10px", minWidth: 0, maxWidth: "100%" },
  notes: { whiteSpace: "pre-line", display: "-webkit-box", WebkitLineClamp: 4, WebkitBoxOrient: "vertical", overflow: "hidden" },
  primary: { borderRadius: "2px", paddingInline: "20px", backgroundColor: "#0078d4",
    ":hover": { backgroundColor: "#106ebe" }, ":disabled": { backgroundColor: tokens.colorNeutralBackgroundDisabled } },
  muted: { color: tokens.colorNeutralForeground2 },
  danger: { color: tokens.colorStatusDangerForeground1 },
});

export default function UpdatePanel({ version, commit, settings, saving, error, save, updates }: UpdateProps) {
  const css = styles();
  const { checking, result, error: failure, check } = updates;
  const [linkError, setLinkError] = useState(false);
  const channel = settings.updateChannel;
  const headline = checking ? "正在检查更新…" : failure ? "检查更新失败"
    : result?.hasUpdate ? "发现可用更新" : !result ? "尚未检查更新"
    : !result.latestTag ? "暂无可用发布" : result.statusMessage;
  const notice = result && !result.latestTag && headline !== result.statusMessage;

  return (
    <div className={css.panel}>
      <div className={css.hero} role="status">
        <div className={css.icon} aria-hidden>
          {checking ? <Spinner size="large" /> : failure ? <ErrorCircleFilled className={css.danger} />
            : result?.hasUpdate ? <ArrowDownloadFilled style={{ color: "#0078d4" }} />
            : headline === "你使用的是最新版本" ? <CheckmarkCircleFilled style={{ color: tokens.colorStatusSuccessForeground1 }} />
            : <ArrowSyncRegular className={css.muted} />}
        </div>
        <div className={css.details}>
          <Title3>{headline}</Title3>
          <Text className={css.muted}>上次检查时间：{result ? new Date(result.checkedAtMs).toLocaleString("zh-CN") : "暂无记录"}</Text>
          <Text className={css.muted}>当前版本：v{version} ({commit})</Text>
          {failure && <Text className={css.danger}>{failure}</Text>}
          {!checking && !failure && notice && <Text>{result.statusMessage}</Text>}
        </div>
      </div>
      <Button appearance="primary" className={css.primary} disabled={checking} onClick={() => void check()}>检查更新</Button>
      {!checking && !failure && result?.hasUpdate && (
        <div className={css.release}>
          <Subtitle1>{result.latestName || result.latestTag} {result.isPrerelease && <Badge appearance="tint">预览版</Badge>}</Subtitle1>
          {result.latestName && result.latestName !== result.latestTag && <Text>{result.latestTag}</Text>}
          {result.publishedAt && <Caption1>发布于 {new Date(result.publishedAt).toLocaleDateString("zh-CN")}</Caption1>}
          {result.notes && <Text className={css.notes}>{result.notes.trim().slice(0, 400)}</Text>}
          <Button appearance="primary" className={css.primary} onClick={() => {
            setLinkError(false);
            void openExternalUrl(result.releaseUrl).catch(() => setLinkError(true));
          }}>前往 Release 页面下载</Button>
          {linkError && <Text role="alert" className={css.danger}>无法打开发布页面，请重试。</Text>}
        </div>
      )}
      <Divider style={{ alignSelf: "stretch" }} />
      <Subtitle1>更新选项</Subtitle1>
      <Field label="更新通道">
        <Dropdown disabled={saving} value={labels[channel]} selectedOptions={[channel]}
          onOptionSelect={(_, { optionValue }) => {
            if (optionValue === "stable" || optionValue === "prerelease") void save({ updateChannel: optionValue });
          }}>
          {Object.entries(labels).map(([key, label]) => <Option key={key} value={key}>{label}</Option>)}
        </Dropdown>
      </Field>
      <Switch label="打开应用时自动检查更新" checked={settings.autoCheckUpdate} disabled={saving}
        onChange={(_, data) => void save({ autoCheckUpdate: data.checked })} />
      {error && <Text role="alert" className={css.danger}>{error}</Text>}
    </div>
  );
}
