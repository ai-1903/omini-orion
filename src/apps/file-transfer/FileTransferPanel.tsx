import { useEffect, useState } from "react";
import { Button, Field, Input, Text, tokens } from "@fluentui/react-components";
import { Play24Regular, Stop24Regular } from "@fluentui/react-icons";
import { call, errorText } from "../../lib/ipc";

interface TransferInfo {
  url: string;
  port: number;
  directory: string;
  qr_svg: string;
}

export default function FileTransferPanel() {
  const [dir, setDir] = useState("");
  const [port, setPort] = useState("");
  const [info, setInfo] = useState<TransferInfo | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    call<TransferInfo | null>("transfer_status")
      .then((i) => setInfo(i ?? null))
      .catch(() => {});
  }, []);

  async function start() {
    setErr("");
    setBusy(true);
    try {
      const p = port.trim() === "" ? null : Number(port);
      setInfo(await call<TransferInfo>("transfer_start", { directory: dir, port: p }));
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  async function stop() {
    setErr("");
    try {
      await call("transfer_stop");
      setInfo(null);
    } catch (e) {
      setErr(errorText(e));
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      <Field label="Folder to share">
        <Input value={dir} onChange={(_, d) => setDir(d.value)} placeholder="/path/to/folder" />
      </Field>
      <Field label="Port (optional, blank = random)">
        <Input value={port} onChange={(_, d) => setPort(d.value)} placeholder="e.g. 8080" />
      </Field>
      <div style={{ display: "flex", gap: 8 }}>
        <Button
          appearance="primary"
          icon={<Play24Regular />}
          onClick={start}
          disabled={busy || !dir.trim()}
        >
          {busy ? "Starting…" : "Start sharing"}
        </Button>
        <Button icon={<Stop24Regular />} onClick={stop} disabled={!info}>
          Stop
        </Button>
      </div>
      {err && (
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          {err}
        </Text>
      )}
      {info && (
        <div
          style={{
            display: "flex",
            flexDirection: "column",
            gap: 12,
            padding: 16,
            borderRadius: tokens.borderRadiusMedium,
            backgroundColor: tokens.colorNeutralBackground2,
            border: `1px solid ${tokens.colorNeutralStroke2}`,
          }}
        >
          <Text>
            Open on any device on the same network: <code>{info.url}</code>
          </Text>
          <div
            style={{
              width: 220,
              padding: 10,
              background: "#fff",
              border: `1px solid ${tokens.colorNeutralStroke2}`,
              borderRadius: tokens.borderRadiusMedium,
            }}
            dangerouslySetInnerHTML={{ __html: info.qr_svg }}
          />
        </div>
      )}
    </div>
  );
}
