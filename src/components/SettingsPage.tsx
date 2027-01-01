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
import UpdatePanel, { type UpdateProps } from "./UpdatePanel";
import { useEffect, useState } from "react";
import {
  Toast, Toaster, ToastTitle, useId, useToastController,
  Badge, Button, Dropdown, Field, Option, Caption1, Card, Input, Link, Subtitle1, Switch, Tab, TabList,
  Text, Title3, makeStyles, tokens,
} from "@fluentui/react-components";
import { Copy20Regular, ColorRegular, Folder20Regular, ArrowDownload20Regular, ArrowSyncRegular, Info20Regular, Rocket20Regular, Search20Regular, Settings20Regular } from "@fluentui/react-icons";
import icon from "../assets/app-icon.png";
import { packages } from "../assets/licenses.json";
import { BRAND } from "../lib/brand";
import DownloadPreferences from "./DownloadPreferences";
import { call, errorText, isTauri } from "../lib/ipc";
import { settingsSection, type SettingsSection } from "../lib/settings";
import { PageEnter } from "./Motion";

const fontLabels = {
  builtin: "内置（Maple Mono CN）",
  system: "系统默认等宽字体",
  custom: "自定义",
};

const generalOptions = [
  ["autoStartSilent", "开机自启（静默启动）", "系统登录时自动在后台启动，不弹出主窗口"],
  ["hideDockInBackground", "后台隐藏 Dock，驻留菜单栏（macOS）", "关闭窗口退入后台时隐藏程序坞图标，仅保留顶部菜单栏图标"],
] as const;

const startupOptions = [
  ["autoStartOmininet", "启动时自动开启局域网服务（Omini Net）", `打开应用后自动启动 ${BRAND.ominiNet.name} 局域网互传服务`],
  ["autoStartMcp", "启动时自动开启 MCP 服务器", "打开应用后自动启动本地 MCP 服务，供 AI 客户端随时连接"],
  ["autoStartChatnet", "启动时自动开启聊天网络（Omini Chat Net）", "打开应用后自动启动聊天网络中枢"],
] as const;

const useStyles = makeStyles({
  layout: {
    display: "grid", gridTemplateColumns: "180px minmax(0, 1fr)", gap: "20px", alignItems: "start",
    "@media (max-width: 680px)": { gridTemplateColumns: "minmax(0, 1fr)" },
  },
  nav: {
    "@media (max-width: 680px)": { flexDirection: "row", flexWrap: "wrap" },
  },
  card: { padding: "clamp(14px, 3vw, 28px)", gap: "16px", overflowWrap: "anywhere" },
  row: {
    display: "flex", alignItems: "center", gap: "10px", flexWrap: "wrap",
    justifyContent: "space-between",
  },
  item: {
    display: "flex", flexDirection: "column", gap: "6px", paddingTop: "16px",
    borderTop: `1px solid ${tokens.colorNeutralStroke2}`,
  },
  filters: { flexWrap: "wrap", "& button": { paddingInline: "6px" } },
});

function About({ version }: { version: string }) {
  const styles = useStyles();
  const [linkError, setLinkError] = useState(false);
  const [filter, setFilter] = useState("all");
  const [query, setQuery] = useState("");
  const results = packages.filter(p =>
    (filter === "all" || filter === p.ecosystem) &&
    [p.name, p.version, p.license, p.description].join(" ").toLowerCase().includes(query.trim().toLowerCase())
  );

  return (
    <Card className={styles.card}>
      <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 10 }}>
        <img src={icon} width={84} height={84} alt="" style={{ borderRadius: "22%", boxShadow: tokens.shadow8 }} />
        <Title3>{BRAND.product.name}</Title3>
        <Badge appearance="tint">v{version}</Badge>
        <Link href={BRAND.product.repoUrl} target="_blank" rel="noopener noreferrer"
          onClick={event => {
            if (!isTauri()) return;
            event.preventDefault();
            setLinkError(false);
            void call("open_external_url", { url: BRAND.product.repoUrl }).catch(() => setLinkError(true));
          }}>项目仓库</Link>
        {linkError && <Text role="alert">无法打开项目仓库，请重试。</Text>}
      </div>
      <Subtitle1>开源软件说明</Subtitle1>
      <div className={styles.row}>
        <TabList className={styles.filters} selectedValue={filter} onTabSelect={(_, d) => setFilter(String(d.value))}>
          <Tab value="all">全部</Tab>
          <Tab value="npm">前端 (npm)</Tab>
          <Tab value="cargo">核心引擎 (Cargo)</Tab>
        </TabList>
        <Input aria-label="搜索开源软件" contentBefore={<Search20Regular />} placeholder="搜索软件或许可证"
          value={query} onChange={(_, d) => setQuery(d.value)} />
      </div>
      {!results.length && <Text>没有找到匹配的软件。</Text>}
      {results.map(p => (
        <div key={`${p.ecosystem}/${p.name}@${p.version}`} className={styles.item}>
          <div className={styles.row}>
            <Text weight="semibold">{p.name} <Caption1>v{p.version}</Caption1></Text>
            <Badge appearance="outline" color="informative">{p.license}</Badge>
          </div>
          <Text style={{ color: tokens.colorNeutralForeground2 }}>{p.description || "暂无说明"}</Text>
          {p.notice && <details><summary>许可证全文</summary><div style={{ whiteSpace: "pre-wrap" }}>{p.notice}</div></details>}
          <Link href={p.url || BRAND.product.repoUrl} target="_blank" rel="noopener noreferrer">查看仓库</Link>
        </div>
      ))}
    </Card>
  );
}

interface LanStatus {
  running: boolean;
  port: number;
  url: string | null;
  error: string | null;
}

function LanWorkbench({ settings, saving }: Pick<Props, "settings" | "saving">) {
  const styles = useStyles();
  const toasterId = useId("lan-workbench");
  const { dispatchToast } = useToastController(toasterId);
  const [status, setStatus] = useState<LanStatus>();
  const [port, setPort] = useState(String(settings.lanWorkbenchPort));
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const enabled = status ? status.running || !!status.error : settings.lanWorkbenchEnabled;
  const url = status?.url;

  useEffect(() => {
    let active = true;
    call<LanStatus>("lan_workbench_status").then(result => {
      if (!active) return;
      setStatus(result);
      setPort(String(result.port));
      setError(result.error ?? "");
    }).catch(e => { if (active) setError(errorText(e)); })
      .finally(() => { if (active) setBusy(false); });
    return () => { active = false; };
  }, []);

  function notify(message: string, intent: "success" | "error") {
    dispatchToast(<Toast><ToastTitle>{message}</ToastTitle></Toast>, { intent });
  }

  async function apply(next: boolean) {
    // A malformed draft must never prevent switching off the listener.
    const value = next ? Number(port) : status?.port ?? settings.lanWorkbenchPort;
    if (!Number.isInteger(value) || value < 1 || value > 65535) {
      notify("请输入 1 到 65535 之间的整数端口", "error");
      return;
    }
    setBusy(true);
    try {
      const result = await call<LanStatus>("lan_workbench_apply", { enabled: next, port: value });
      setStatus(result);
      setPort(String(result.port));
      setError("");
      notify(result.url ? "已生效：局域网工作台运行在 " + result.url : "已关闭局域网工作台", "success");
    } catch (e) {
      setError(errorText(e));
      notify(errorText(e), "error");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className={styles.item}>
      <Toaster toasterId={toasterId} />
      <div className={styles.row}>
        <div style={{ display: "grid", flex: "1 1 180px", gap: 4 }}>
          <Text weight="semibold">对局域网开放工作台</Text>
          <Caption1 style={{ color: tokens.colorNeutralForeground2 }}>
            开启后随应用启动。局域网设备无需登录即可通过 HTTP 访问，请仅在可信网络中使用。
          </Caption1>
        </div>
        <Switch aria-label="对局域网开放工作台" checked={enabled} disabled={busy || saving}
          onChange={(_, d) => void apply(d.checked)} />
      </div>
      <div className={styles.row} style={{ justifyContent: "flex-start", alignItems: "end" }}>
        <Field label="工作台局域网端口">
          <Input type="number" min={1} max={65535} value={port} disabled={busy}
            onChange={(_, d) => setPort(d.value)} />
        </Field>
        <Button disabled={!enabled || busy || saving} onClick={() => void apply(true)}>应用</Button>
      </div>
      {url && <div className={styles.row} style={{ justifyContent: "flex-start" }}>
        <Badge appearance="tint" color="success">{url}</Badge>
        <Button size="small" icon={<Copy20Regular />} onClick={async () => {
          try {
            await navigator.clipboard.writeText(url);
            notify("已复制工作台地址", "success");
          } catch { notify("无法复制工作台地址", "error"); }
        }}>复制</Button>
      </div>}
      {error && <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>{error}</Text>}
    </div>
  );
}

interface Props extends UpdateProps {
  section: SettingsSection;
  onSectionChange: (section: SettingsSection) => void;
  onReplay: () => void;
}

export default function SettingsPage(props: Props) {
  const { section, onSectionChange, version, settings, saving, error, save, onReplay } = props;
  const styles = useStyles();
  return (
    <div className={styles.layout}>
      <TabList vertical className={styles.nav} selectedValue={section}
        onTabSelect={(_, d) => onSectionChange(settingsSection(d.value))}>
        <Tab value="general" icon={<Settings20Regular />}>通用</Tab>
        <Tab value="appearance" icon={<ColorRegular />}>外观</Tab>
        <Tab value="startup" icon={<Rocket20Regular />}>启动项</Tab>
        <Tab value="file" icon={<Folder20Regular />}>文件</Tab>
        <Tab value="downloader" icon={<ArrowDownload20Regular />}>下载助理</Tab>
        <Tab value="update" icon={<ArrowSyncRegular />}>更新</Tab>
        <Tab value="about" icon={<Info20Regular />}>关于</Tab>
      </TabList>
      <PageEnter key={section}>
        <div>
          {section === "appearance" ? (
            <Card className={styles.card}>
              <Subtitle1>外观</Subtitle1>
              <div className={styles.row}>
                <div style={{ display: "grid", gap: 4 }}>
                  <Text weight="semibold">代码块深色模式</Text>
                  <Caption1>代码块和编辑器使用 {settings.codeBlockDarkMode ? "Xcode 深色" : "Xcode 浅色"} 配色</Caption1>
                </div>
                <Switch aria-label="代码块深色模式" checked={settings.codeBlockDarkMode}
                  onChange={(_, d) => void save({ codeBlockDarkMode: d.checked })} />
              </div>
              <Field label="代码字体">
                <Dropdown selectedOptions={[settings.codeFontMode]} value={fontLabels[settings.codeFontMode]}
                  onOptionSelect={(_, { optionValue }) => {
                    if (optionValue === "system" || optionValue === "custom" || optionValue === "builtin")
                      void save({ codeFontMode: optionValue });
                  }}>
                  {Object.entries(fontLabels).map(([value, label]) => <Option key={value} value={value}>{label}</Option>)}
                </Dropdown>
              </Field>
              {settings.codeFontMode === "custom" && (
                <Input aria-label="自定义代码字体" placeholder="输入系统中已安装的字体名称，例如 JetBrains Mono"
                  value={settings.codeFontCustom} onChange={(_, d) => void save({ codeFontCustom: d.value })} />
              )}
              {error && <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>{error}</Text>}
            </Card>
          ) : section === "file" ? (
            <Card className={styles.card}>
              <Subtitle1>文件比较</Subtitle1>
              <Field label="「新增」标记所在侧" validationMessage={error || undefined}>
                <Dropdown disabled={saving} selectedOptions={[settings.fileCompareAddedSide]}
                  value={settings.fileCompareAddedSide === "left" ? "左侧" : "右侧（默认）"}
                  onOptionSelect={(_, d) => void save({ fileCompareAddedSide: d.optionValue === "left" ? "left" : "right" })}>
                  <Option value="right">右侧（默认）</Option>
                  <Option value="left">左侧</Option>
                </Dropdown>
              </Field>
            </Card>
          ) : section === "downloader" ? (
            <DownloadPreferences settings={settings.downloader} saving={saving} error={error} save={save} />
          ) : section === "update" ? <UpdatePanel {...props} /> : section === "about" ? <About version={version} /> : (
            <Card className={styles.card}>
              <Subtitle1>{section === "startup" ? "启动项" : "通用"}</Subtitle1>
              {(section === "startup" ? startupOptions : generalOptions).map(([key, title, description]) => (
                <div key={key} className={styles.item}>
                  <div className={styles.row}>
                    <div style={{ display: "grid", flex: "1 1 160px", gap: 4 }}>
                      <Text weight="semibold">{title}</Text>
                      <Caption1 id={key} style={{ color: tokens.colorNeutralForeground2 }}>{description}</Caption1>
                    </div>
                    <Switch aria-label={title} aria-describedby={key} disabled={saving} checked={settings[key]}
                      onChange={(_, d) => void save({ [key]: d.checked })} />
                  </div>
                </div>
              ))}
              {error && <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>{error}</Text>}
              {section === "general" && isTauri() && <LanWorkbench settings={settings} saving={saving} />}
              {section === "general" && <Button style={{ alignSelf: "start" }} disabled={saving} onClick={onReplay}>重新查看「开始」欢迎页</Button>}
            </Card>
          )}
        </div>
      </PageEnter>
    </div>
  );
}
