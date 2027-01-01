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
import { useUpdates } from "./lib/updater";
import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import {
  Badge,
  Button,
  Caption1,
  Card,
  Title2,
  makeStyles,
  shorthands,
  tokens,
} from "@fluentui/react-components";
import { ArrowLeft20Regular } from "@fluentui/react-icons";
import { APPS, MENU_CATEGORIES } from "./apps/catalog";
import type { AppId, TopMenuId } from "./apps/types";
import AppIcon from "./apps/AppIcon";
import { useOminiNet } from "./lib/ominiNet";
import DeleteAuthBanner from "./components/DeleteAuthBanner";
import IncomingTransferBanner from "./components/IncomingTransferBanner";
import { listen } from "@tauri-apps/api/event";
import WelcomeScreen from "./components/WelcomeScreen";
import { settingsSection, useSettings, type SettingsSection } from "./lib/settings";
import TopNavBar from "./components/TopNavBar";
import MegaMenu from "./components/MegaMenu";
import { PageEnter } from "./components/Motion";
import { call, isTauri } from "./lib/ipc";

const DuplicateFilesPanel = lazy(() => import("./apps/file-audit/DuplicateFilesPanel"));
const LargeFilesPanel = lazy(() => import("./apps/file-audit/LargeFilesPanel"));
const BatchRenamePanel = lazy(() => import("./apps/batch-rename/BatchRenamePanel"));
const PortGuardPanel = lazy(() => import("./apps/port-guard/PortGuardPanel"));
const MediaTransferPanel = lazy(() => import("./apps/media-transfer/MediaTransferPanel"));
const CoderPanel = lazy(() => import("./apps/coder/CoderPanel"));
const ChatNetworkPanel = lazy(() => import("./apps/chat-network/ChatNetworkPanel"));
const DownloadAssistantPanel = lazy(() => import("./apps/download-assistant/DownloadAssistantPanel"));
const FileTransferPanel = lazy(() => import("./apps/file-transfer/FileTransferPanel"));
const FileComparePanel = lazy(() => import("./apps/file-compare/FileComparePanel"));
const QuickPackPanel = lazy(() => import("./apps/quick-pack/QuickPackPanel"));
const BatchUnzipPanel = lazy(() => import("./apps/batch-unzip/BatchUnzipPanel"));
const FileChecksumPanel = lazy(() => import("./apps/file-checksum/FileChecksumPanel"));
const JsonYamlPanel = lazy(() => import("./apps/json-yaml/JsonYamlPanel"));
const QrCodePanel = lazy(() => import("./apps/qrcode/QrCodePanel"));
const McpPanel = lazy(() => import("./apps/mcp/McpPanel"));
const SettingsPage = lazy(() => import("./components/SettingsPage"));
const HomePage = lazy(() => import("./components/HomePage"));

interface TransferStatus {
  url: string;
}

const useStyles = makeStyles({
  shell: {
    height: "100vh",
    overflow: "hidden",
    display: "flex",
    flexDirection: "column",
    backgroundColor: tokens.colorNeutralBackground2,
    color: tokens.colorNeutralForeground1,
  },
  content: {
    flex: 1,
    minHeight: 0,
    overflowY: "auto",
    overscrollBehavior: "contain",
  },
  appWorkspace: {
    flex: 1,
    width: "100%",
    maxWidth: "1080px",
    margin: "0 auto",
    padding: "clamp(12px, 2vw, 24px)",
    boxSizing: "border-box",
    display: "flex",
    flexDirection: "column",
    gap: tokens.spacingVerticalL,
  },
  appHeaderRow: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: tokens.spacingHorizontalM,
    flexWrap: "wrap",
  },
  appIdentity: {
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalM,
  },
  appIconCard: {
    width: "48px",
    height: "48px",
    borderRadius: tokens.borderRadiusLarge,
    backgroundColor: tokens.colorBrandBackground2,
    color: tokens.colorBrandForeground1,
    ...shorthands.border("1px", "solid", tokens.colorBrandStroke2),
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    flexShrink: 0,
  },
  panelCard: {
    padding: "clamp(12px, 2vw, 24px)",
    overflowWrap: "anywhere",
    "& input, & textarea": { minWidth: 0 },
    borderRadius: tokens.borderRadiusLarge,
    backgroundColor: tokens.colorNeutralBackground1,
  },
});

function Panel({ id }: { id: AppId }) {
  switch (id) {
    case "duplicate-files":
      return <DuplicateFilesPanel />;
    case "large-files":
      return <LargeFilesPanel />;
    case "batch-rename":
      return <BatchRenamePanel />;
    case "port-guard":
      return <PortGuardPanel />;
    case "media-transfer":
      return <MediaTransferPanel />;
    case "coder":
      return <CoderPanel />;

    case "quick-pack":
      return <QuickPackPanel />;
    case "batch-unzip":
      return <BatchUnzipPanel />;
    case "file-checksum":
      return <FileChecksumPanel />;
    case "json-yaml":
      return <JsonYamlPanel />;
    case "mcp-server":
      return <McpPanel />;
    case "qrcode":
      return <QrCodePanel />;
  }
}

export default function App() {
  const styles = useStyles();
  const [active, setActive] = useState<AppId | null>(() =>
    !isTauri() && new URLSearchParams(window.location.search).get("preview") === "chatnet" ? "chat-network" : null,
  );
  const [openMenu, setOpenMenu] = useState<TopMenuId | null>(null);
  const [activeTransferUrl, setActiveTransferUrl] = useState<string | null>(null);

  const preferences = useSettings();
  const updates = useUpdates(preferences.data?.settings);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsTab, setSettingsTab] = useState<SettingsSection>("general");
  const [welcomeOverride, setWelcomeOverride] = useState<boolean>();
  const service = useOminiNet();
  const alias = service.status?.running ? service.status.broadcast_alias : null;
  const transferSummary = [alias, activeTransferUrl].filter(Boolean).join(" · ") || null;

  useEffect(() => {
    if (!isTauri() || active === "file-transfer") return;
    let cancelled = false;
    call<TransferStatus | null>("transfer_status")
      .then((info) => { if (!cancelled) setActiveTransferUrl(info?.url ?? null); })
      .catch(() => { if (!cancelled) setActiveTransferUrl(null); });
    return () => { cancelled = true; };
  }, [active]);

  const app = APPS.find((a) => a.id === active) ?? null;
  const appCategory = app
    ? MENU_CATEGORIES.find((c) => c.id === app.category)?.label ?? app.category
    : null;

  function handleToggleMenu(menu: TopMenuId) {
    setOpenMenu((prev) => (prev === menu ? null : menu));
  }

  function handleSelectApp(id: AppId) {
    if (!APPS.some(app => app.id === id)) return;
    setSettingsOpen(false);
    setActive(id);
    setOpenMenu(null);
  }

  function handleGoHome() {
    setSettingsOpen(false);
    setActive(null);
    setOpenMenu(null);
  }

  const openSettings = useCallback((section: SettingsSection) => {
    setSettingsTab(section);
    setActive(null);
    setOpenMenu(null);
    setSettingsOpen(true);
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    const subscription = listen<string>("navigate-settings", (event) => {
      openSettings(settingsSection(event.payload));
      setWelcomeOverride(false);
    });
    return () => { void subscription.then((unlisten) => unlisten()); };
  }, [openSettings]);

  const { data, saving, error, save } = preferences;
  if (!data) {
    return error ? <Button onClick={preferences.retry}>{error}</Button> : null;
  }
  if (welcomeOverride ?? (data.version !== data.settings.lastSeenVersion)) {
    return (
      <div className={styles.shell}>
        <div className={styles.content}>
          <WelcomeScreen saving={saving} error={error} onStart={async () => {
            if (await save({ lastSeenVersion: data.version })) {
              setWelcomeOverride(false);
              handleGoHome();
            }
          }} />
        </div>
      </div>
    );
  }

  return (
    <div className={styles.shell}>
      <TopNavBar
        openMenu={openMenu}
        activeApp={active}
        transferSummary={transferSummary}
        onToggleMenu={handleToggleMenu}
        onSettings={() => openSettings("general")}
        onGoHome={handleGoHome}
        onSelectApp={handleSelectApp}
      />

      <DeleteAuthBanner />
      <IncomingTransferBanner pending={service.pending} respond={service.respond} />

      <MegaMenu
        openMenu={openMenu}
        activeApp={active}
        onSelectApp={handleSelectApp}
        onSettings={() => openSettings("general")}
        onGoHome={handleGoHome}
        onClose={() => setOpenMenu(null)}
      />

      <div className={styles.content}>
        <Suspense fallback={<Caption1>正在加载…</Caption1>}>
          {settingsOpen ? (
            <PageEnter>
              <main className={styles.appWorkspace}>
                <div className={styles.appHeaderRow}>
                  <Title2>设置</Title2>
                  <Button appearance="subtle" icon={<ArrowLeft20Regular />} onClick={handleGoHome}>返回工作台</Button>
                </div>
                <SettingsPage updates={updates} section={settingsTab} onSectionChange={setSettingsTab} {...data} saving={saving} error={error} save={save} onReplay={() => setWelcomeOverride(true)} />
              </main>
            </PageEnter>
          ) : active === "chat-network" ? (
            <PageEnter key="chat-network">
              <ChatNetworkPanel onBack={handleGoHome} />
            </PageEnter>
          ) : app ? (
            <PageEnter key={app.id}>
              <main className={styles.appWorkspace}>
                <div className={styles.appHeaderRow}>
                  <div className={styles.appIdentity}>
                    <div className={styles.appIconCard}>
                      <AppIcon name={app.icon} size={22} />
                    </div>
                    <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
                      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                        <Title2>{app.name}</Title2>
                        {appCategory && (
                          <Badge appearance="tint" color="brand" size="small">
                            {appCategory}
                          </Badge>
                        )}
                      </div>
                      <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>
                        {app.description}
                      </Caption1>
                    </div>
                  </div>

                  <Button
                    appearance="subtle"
                    icon={<ArrowLeft20Regular />}
                    onClick={handleGoHome}
                  >
                    返回工作台
                  </Button>
                </div>

                <Card appearance="outline" className={styles.panelCard} style={app.id === "qrcode" ? { overflow: "visible" } : undefined}>
                  {app.id === "download-assistant" ? (
                    <DownloadAssistantPanel settings={data.settings.downloader} onSettings={() => openSettings("downloader")} />
                  ) : app.id === "file-compare" ? (
                    <FileComparePanel addedSide={data.settings.fileCompareAddedSide} />
                  ) : app.id === "file-transfer" ? (
                    <FileTransferPanel service={service} onUrl={setActiveTransferUrl} />
                  ) : (
                    <Panel id={app.id} />
                  )}
                </Card>
              </main>
            </PageEnter>
          ) : (
            <HomePage
              transferSummary={transferSummary}
              onSelectApp={handleSelectApp}
              onOpenMenu={setOpenMenu}
            />
          )}
        </Suspense>
      </div>
    </div>
  );
}
