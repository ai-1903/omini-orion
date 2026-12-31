import { useState } from "react";
import {
  Button,
  Card,
  Caption1,
  Subtitle1,
  Title2,
  tokens,
} from "@fluentui/react-components";
import { ArrowLeft24Regular } from "@fluentui/react-icons";
import { APPS } from "./apps/catalog";
import type { AppId } from "./apps/types";
import AppIcon from "./apps/AppIcon";
import FileTransferPanel from "./apps/file-transfer/FileTransferPanel";
import QuickPackPanel from "./apps/quick-pack/QuickPackPanel";
import BatchUnzipPanel from "./apps/batch-unzip/BatchUnzipPanel";
import JsonYamlPanel from "./apps/json-yaml/JsonYamlPanel";
import QrCodePanel from "./apps/qrcode/QrCodePanel";

function Panel({ id }: { id: AppId }) {
  switch (id) {
    case "file-transfer":
      return <FileTransferPanel />;
    case "quick-pack":
      return <QuickPackPanel />;
    case "batch-unzip":
      return <BatchUnzipPanel />;
    case "json-yaml":
      return <JsonYamlPanel />;
    case "qrcode":
      return <QrCodePanel />;
  }
}

export default function App() {
  const [active, setActive] = useState<AppId | null>(null);
  const app = APPS.find((a) => a.id === active) ?? null;

  return (
    <div
      style={{
        minHeight: "100vh",
        display: "flex",
        flexDirection: "column",
        backgroundColor: tokens.colorNeutralBackground2,
        color: tokens.colorNeutralForeground1,
      }}
    >
      {app && (
        <header style={{ display: "flex", alignItems: "center", padding: "12px 16px" }}>
          <Button
            appearance="subtle"
            icon={<ArrowLeft24Regular />}
            onClick={() => setActive(null)}
          >
            Home
          </Button>
        </header>
      )}

      {app ? (
        <main
          style={{
            flex: 1,
            width: "100%",
            maxWidth: 820,
            margin: "0 auto",
            padding: "0 24px 48px",
            boxSizing: "border-box",
          }}
        >
          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: 12,
              marginBottom: 18,
            }}
          >
            <Card
              appearance="outline"
              size="small"
              style={{ width: 48, height: 48, justifyContent: "center", alignItems: "center" }}
            >
              <AppIcon name={app.icon} size={20} />
            </Card>
            <div>
              <Title2>{app.name}</Title2>
              <Caption1>{app.subtitle}</Caption1>
            </div>
          </div>
          <Card appearance="outline" style={{ padding: 22 }}>
            <Panel id={app.id} />
          </Card>
        </main>
      ) : (
        <main
          style={{
            flex: 1,
            display: "flex",
            justifyContent: "center",
            padding: "32px 24px 48px",
          }}
        >
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fill, minmax(124px, 1fr))",
              gap: 16,
              width: "100%",
              maxWidth: 720,
              alignContent: "start",
            }}
          >
            {APPS.map((a) => (
              <Card
                key={a.id}
                appearance="outline"
                onClick={() => setActive(a.id)}
                title={a.subtitle}
                style={{
                  display: "flex",
                  flexDirection: "column",
                  alignItems: "center",
                  justifyContent: "center",
                  gap: 10,
                  padding: "20px 8px",
                  minHeight: 112,
                  cursor: "pointer",
                  textAlign: "center",
                  alignSelf: "stretch",
                }}
              >
                <AppIcon name={a.icon} />
                <Subtitle1 style={{ textAlign: "center" }}>{a.name}</Subtitle1>
              </Card>
            ))}
          </div>
        </main>
      )}
    </div>
  );
}
