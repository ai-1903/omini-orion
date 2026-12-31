import { useEffect, useState } from "react";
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
import IncomingTransferBanner from "./components/IncomingTransferBanner";
import FileTransferPanel from "./apps/file-transfer/FileTransferPanel";
import QuickPackPanel from "./apps/quick-pack/QuickPackPanel";
import BatchUnzipPanel from "./apps/batch-unzip/BatchUnzipPanel";
import FileChecksumPanel from "./apps/file-checksum/FileChecksumPanel";
import JsonYamlPanel from "./apps/json-yaml/JsonYamlPanel";
import QrCodePanel from "./apps/qrcode/QrCodePanel";
import TopNavBar from "./components/TopNavBar";
import MegaMenu from "./components/MegaMenu";
import HomePage from "./components/HomePage";
import { PageEnter } from "./components/Motion";
import { call, isTauri } from "./lib/ipc";

interface TransferStatus {
  url: string;
}

const useStyles = makeStyles({
  shell: {
    minHeight: "100vh",
    display: "flex",
    flexDirection: "column",
    backgroundColor: tokens.colorNeutralBackground2,
    color: tokens.colorNeutralForeground1,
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

    case "quick-pack":
      return <QuickPackPanel />;
    case "batch-unzip":
      return <BatchUnzipPanel />;
    case "file-checksum":
      return <FileChecksumPanel />;
    case "json-yaml":
      return <JsonYamlPanel />;
    case "qrcode":
      return <QrCodePanel />;
  }
}

export default function App() {
  const styles = useStyles();
  const [active, setActive] = useState<AppId | null>(null);
  const [openMenu, setOpenMenu] = useState<TopMenuId | null>(null);
  const [activeTransferUrl, setActiveTransferUrl] = useState<string | null>(null);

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
    setActive(id);
    setOpenMenu(null);
  }

  function handleGoHome() {
    setActive(null);
    setOpenMenu(null);
  }

  return (
    <div className={styles.shell}>
      <TopNavBar
        openMenu={openMenu}
        activeApp={active}
        transferSummary={transferSummary}
        onToggleMenu={handleToggleMenu}
        onGoHome={handleGoHome}
        onSelectApp={handleSelectApp}
      />

      <IncomingTransferBanner pending={service.pending} respond={service.respond} />

      <MegaMenu
        openMenu={openMenu}
        activeApp={active}
        onSelectApp={handleSelectApp}
        onGoHome={handleGoHome}
        onClose={() => setOpenMenu(null)}
      />

      {app ? (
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

            <Card appearance="outline" className={styles.panelCard}>
              {app.id === "file-transfer" ? (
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
    </div>
  );
}
