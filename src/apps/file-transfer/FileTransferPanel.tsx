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
import { BRAND } from "../../lib/brand";
import type { OminiNet } from "../../lib/ominiNet";
import { useEffect, useState } from "react";
import { Button, Field, Input, Tab, TabList, Text, tokens } from "@fluentui/react-components";
import { Play24Regular, Stop24Regular } from "@fluentui/react-icons";
import OminiNetPanel from "./OminiNetPanel";
import DropZone from "../../components/DropZone";
import { RevealPresence } from "../../components/Motion";
import { call, errorText, isTauri } from "../../lib/ipc";

interface TransferInfo {
  url: string;
  port: number;
  directory: string;
  qr_svg: string;
}

type StatusHandler = (value: string | null) => void;

export default function FileTransferPanel({ service, onUrl }: {
  service: OminiNet;
  onUrl: StatusHandler;
}) {
  const [net, setNet] = useState(true);
  return (
    <>
      <TabList selectedValue={net ? "net" : "web"} onTabSelect={(_, data) => setNet(data.value === "net")}>
        <Tab value="net">{BRAND.ominiNet.name} 互传</Tab>
        <Tab value="web">网页共享</Tab>
      </TabList>
      <div hidden={!net}><OminiNetPanel {...service} /></div>
      <div hidden={net}><WebShare onUrl={onUrl} /></div>
    </>
  );
}

function WebShare({ onUrl }: { onUrl: StatusHandler }) {
  const [dirs, setDirs] = useState<string[]>([]);
  const [port, setPort] = useState("");
  const [info, setInfo] = useState<TransferInfo | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => onUrl(info?.url ?? null), [info, onUrl]);

  const dir = dirs[0] ?? "";

  useEffect(() => {
    if (!isTauri()) return;
    call<TransferInfo | null>("transfer_status")
      .then((i) => {
        if (i) {
          setInfo(i);
          if (i.directory) setDirs([i.directory]);
        }
      })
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
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <DropZone scopedDrop
        label="共享文件夹"
        hint="同一局域网内的设备可通过 HTTP 访问此文件夹"
        mode="folder"
        paths={dirs}
        onChange={setDirs}
        manualPlaceholder="输入共享文件夹路径"
      />
      <Field label="端口（留空则随机分配）" style={{ maxWidth: 260 }}>
        <Input value={port} onChange={(_, d) => setPort(d.value)} placeholder="例如 8080" />
      </Field>
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        <Button
          appearance="primary"
          icon={<Play24Regular />}
          onClick={start}
          disabled={busy || !dir.trim()}
        >
          {busy ? "正在启动…" : "开始共享"}
        </Button>
        <Button icon={<Stop24Regular />} onClick={stop} disabled={!info}>
          停止共享
        </Button>
      </div>

      <RevealPresence visible={Boolean(err)} unmountOnExit>
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          {err}
        </Text>
      </RevealPresence>

      <RevealPresence visible={Boolean(info)} unmountOnExit>
        <div>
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
                在同一局域网内扫码或打开 <code>{info.url}</code>
              </Text>
              <div
                style={{
                  width: "min(100%, 220px)",
                  aspectRatio: "1",
                  boxSizing: "border-box",
                  padding: 10,
                  background: "#fff",
                  border: `1px solid ${tokens.colorNeutralStroke2}`,
                  borderRadius: tokens.borderRadiusMedium,
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  overflow: "hidden",
                }}
                dangerouslySetInnerHTML={{ __html: info.qr_svg }}
              />
            </div>
          )}
        </div>
      </RevealPresence>
    </div>
  );
}
