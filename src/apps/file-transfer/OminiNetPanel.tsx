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
import { useEffect, useState } from "react";
import {
  Badge, Button, Caption1, Card, Input, ProgressBar, Spinner, Subtitle1, Text, Title3,
  makeStyles, tokens,
} from "@fluentui/react-components";
import {
  ArrowSync20Regular, CheckmarkCircle20Filled, Desktop20Regular,
  Play20Regular, Send20Regular, Stop20Regular,
} from "@fluentui/react-icons";
import PathPickerField from "../../components/PathPickerField";
import DropZone from "../../components/DropZone";
import { RevealPresence, StaggerItem } from "../../components/Motion";
import { call, errorText, isTauri } from "../../lib/ipc";

import { formatSize, formatSpeed, type OminiNet, type OminiNetStatus, type OminiNetPeer } from "../../lib/ominiNet";

export interface OminiNetSendResult {
  session_id: string;
  sent_files: string[];
  failed_files: string[];
}

const useStyles = makeStyles({
  stack: { display: "grid", gridTemplateColumns: "minmax(0, 1fr)", gap: "16px" },
  columns: {
    display: "grid",
    gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 340px), 1fr))",
    gap: "20px",
    minWidth: 0,
  },
  row: { display: "flex", flexWrap: "wrap", alignItems: "center", gap: "10px" },
  identity: {
    padding: "18px",
    backgroundColor: tokens.colorNeutralBackground2,
    borderRadius: tokens.borderRadiusLarge,
  },
  section: { display: "flex", flexDirection: "column", gap: "12px", minWidth: 0 },
  brand: { color: tokens.colorBrandForeground1 },
  muted: { color: tokens.colorNeutralForeground3 },
  empty: {
    padding: "20px",
    textAlign: "center",
    color: tokens.colorNeutralForeground3,
    backgroundColor: tokens.colorNeutralBackground2,
    borderRadius: tokens.borderRadiusMedium,
  },
  record: {
    display: "grid",
    gridTemplateColumns: "2fr 1.5fr 1fr 3fr",
    gap: "8px",
    padding: "8px",
    borderBottom: `1px solid ${tokens.colorNeutralStroke2}`,
  },
});

const deviceTypes: Record<string, string> = {
  mobile: "移动设备",
  desktop: "电脑",
  web: "浏览器",
  server: "服务器",
  headless: "无界面设备",
  tablet: "平板电脑",
};

function address(ip: string, port: number) {
  return `${ip.includes(":") ? "[" + ip + "]" : ip}:${port}`;
}

export default function OminiNetPanel({ activeTransfer, status, setStatus, syncError, pending }: OminiNet) {
  const styles = useStyles();
  const desktop = isTauri();
  const [draft, setDraft] = useState<string>();
  const [saveDir, setSaveDir] = useState("");
  const [paths, setPaths] = useState<string[]>([]);
  const [selected, setSelected] = useState("");
  const [busy, setBusy] = useState<"name" | "start" | "stop" | "scan" | "send" | null>(null);
  const [error, setError] = useState("");
  const [result, setResult] = useState<OminiNetSendResult | null>(null);

  const running = status?.running ?? false;
  const name = draft ?? status?.custom_name ?? "";
  const ip = status?.local_ip || (desktop ? "待检测" : "127.0.0.1");
  const alias = status?.broadcast_alias || `${BRAND.ominiNet.broadcastPrefix}${name.trim() || ip}`;
  const peers = status?.running ? status.peers : [];
  const peer = peers.find((p) => p.fingerprint === selected);
  const received = status?.received ?? [];
  const sending = busy === "send";
  const updating = busy !== null && !sending;

  useEffect(() => {
    if (!peer) setSelected("");
  }, [peer]);

  async function run(action: NonNullable<typeof busy>) {
    setError("");
    setBusy(action);
    try {
      switch (action) {
        case "name":
          if (desktop) {
            setStatus(await call<OminiNetStatus>("omininet_set_name", { name: name.trim() }));
            setDraft(undefined);
          } else {
            setDraft(name.trim());
          }
          break;
        case "start":
          setStatus(await call<OminiNetStatus>("omininet_start", {
            name: name.trim() || null, saveDir: saveDir.trim() || null, port: null,
          }));
          setDraft(undefined);
          break;
        case "stop":
          await call<void>("omininet_stop");
          setStatus((prev) => prev && { ...prev, running: false, peers: [], pending: [] });
          break;
        case "scan": {
          const found = await call<OminiNetPeer[]>("omininet_scan");
          setStatus((prev) => prev && { ...prev, peers: found });
          break;
        }
        case "send":
          if (!peer || !paths.length) return;
          setResult(null);
          setResult(await call<OminiNetSendResult>("omininet_send", {
            peerFingerprint: peer.fingerprint, paths,
          }));
          break;
      }
    } catch (e) {
      setError(`操作失败：${errorText(e)}`);
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className={styles.stack}>
      <StaggerItem>
        <Card appearance="outline" className={styles.identity}>
          <div className={styles.columns}>
            <div className={styles.section}>
              <div className={styles.row}>
                <Title3 className={styles.brand}>{alias}</Title3>
                <Badge appearance="tint" color={running ? "success" : "informative"}>
                  {running ? "运行中" : "未启动"}
                </Badge>
                {pending.length > 0 && (
                  <Badge appearance="tint" color="brand">待处理的接收请求：{pending.length}</Badge>
                )}
              </div>
              <div className={styles.row}>
                <Text>本机 IP：{ip}</Text>
                {status?.running && <Caption1>{status.protocol}://{address(ip, status.port)}</Caption1>}
              </div>
              <div className={styles.row}>
                <Input
                  aria-label="自定义设备名称"
                  style={{ flex: "1 1 250px", minWidth: 0 }}
                  contentBefore={<span className={styles.brand} style={{ whiteSpace: "pre" }}>{BRAND.ominiNet.broadcastPrefix}</span>}
                  value={name}
                  disabled={updating}
                  placeholder="留空则默认使用本机 IP"
                  onChange={(_, data) => setDraft(data.value)}
                />
                <Button disabled={!!busy} onClick={() => run("name")}>应用名称</Button>
              </div>
              {!desktop && <Caption1 className={styles.muted}>浏览器仅供预览，请在桌面版中启动互传。</Caption1>}
              <div className={styles.row} style={{ marginTop: "auto" }}>
                <Button
                  appearance={running ? "secondary" : "primary"}
                  icon={running ? <Stop20Regular /> : <Play20Regular />}
                  disabled={!!busy || !desktop || (!status && !syncError)}
                  onClick={() => run(running ? "stop" : "start")}
                >
                  {running ? "停止服务" : `启动 ${BRAND.ominiNet.name}`}
                </Button>
                <Button
                  icon={busy === "scan" ? <Spinner size="tiny" /> : <ArrowSync20Regular />}
                  disabled={!running || !!busy}
                  onClick={() => run("scan")}
                >重新扫描设备</Button>
              </div>
            </div>
            <div className={styles.section}>
              <PathPickerField mode="folder" label="接收保存目录" placeholder="留空则使用默认下载目录"
                value={saveDir} onChange={setSaveDir} />
              {status?.running && (
                <Caption1 className={styles.muted}>当前保存至 {status.save_dir}。目录更改将在下次启动时生效。</Caption1>
              )}
            </div>
          </div>
        </Card>
      </StaggerItem>

      <RevealPresence visible={!!activeTransfer} unmountOnExit>
        <Card appearance="outline" style={{ overflowWrap: "anywhere" }}>
          {activeTransfer && <>
            <Subtitle1>
              {activeTransfer.direction === "send" ? "正在发送给" : "正在接收来自"} {activeTransfer.peer_alias}
            </Subtitle1>
            <Text>{activeTransfer.current_file}（{activeTransfer.completed_files} / {activeTransfer.total_files}）</Text>
            <ProgressBar aria-label="文件传输进度" value={activeTransfer.percent / 100} />
            <div className={styles.row}>
              <Text weight="semibold" className={styles.brand}>{Math.round(activeTransfer.percent)}%</Text>
              <Text>{formatSize(activeTransfer.transferred_bytes)} / {formatSize(activeTransfer.total_bytes)}</Text>
              <Text style={{ marginLeft: "auto" }}>{formatSpeed(activeTransfer.speed_bytes_per_sec)}</Text>
            </div>
          </>}
        </Card>
      </RevealPresence>

      <RevealPresence visible={!!error || !!syncError} unmountOnExit>
        <Text role="alert" style={{ overflowWrap: "anywhere", color: tokens.colorStatusDangerForeground1 }}>
          {error || syncError}
        </Text>
      </RevealPresence>

      <div className={styles.columns}>
        <div className={styles.section}>
          <div className={styles.row}>
            <Subtitle1>发现的设备</Subtitle1>
            <Badge appearance="tint" color="brand">{peers.length}</Badge>
          </div>
          {!peers.length && (
            <Text className={styles.empty}>
              {running ? `正在监听局域网内的 LocalSend 与 ${BRAND.product.name} 设备…` : `启动 ${BRAND.ominiNet.name} 后，即可发现同一局域网内的设备。`}
            </Text>
          )}
          {peers.map((p, i) => {
            const checked = selected === p.fingerprint;
            return (
              <StaggerItem key={p.fingerprint} delay={Math.min(i * 35, 175)}>
                <Card appearance="outline" role="button" aria-pressed={checked}
                  onClick={() => {
                    if (sending) return;
                    setSelected(checked ? "" : p.fingerprint);
                    setResult(null);
                  }}
                  style={checked ? {
                    boxShadow: `0 0 0 2px ${tokens.colorBrandStroke1}`,
                    backgroundColor: tokens.colorBrandBackground2,
                  } : undefined}>
                  <div className={styles.row}>
                    {checked ? <CheckmarkCircle20Filled className={styles.brand} /> : <Desktop20Regular />}
                    <Text weight="semibold">{p.alias}</Text>
                    <Badge appearance="tint" color={checked ? "brand" : "informative"}
                      style={{ maxWidth: "100%", whiteSpace: "normal", height: "auto" }}>
                      {p.device_model || deviceTypes[p.device_type?.toLowerCase() ?? ""] || "未知设备"}
                    </Badge>
                  </div>
                  <Caption1 className={styles.muted}>{address(p.ip, p.port)}</Caption1>
                </Card>
              </StaggerItem>
            );
          })}
        </div>
        <div className={styles.section}>
          <Subtitle1>发送文件</Subtitle1>
          <DropZone scopedDrop mode="file" multiple label="选择要发送的文件" paths={paths}
            onChange={(next) => { setPaths(next); setResult(null); }} />
          <div className={styles.row}>
            <Button appearance="primary" disabled={!!busy || !peer || !paths.length}
              icon={sending ? <Spinner size="tiny" /> : <Send20Regular />} onClick={() => run("send")}>
              {sending ? "正在发送…" : "发送到选中设备"}
            </Button>
            {peer && <Caption1>接收设备：{peer.alias}</Caption1>}
          </div>
          {sending && !activeTransfer && <Text role="status" className={styles.brand}>正在发送（等待对方在设备上点击接收）…</Text>}
          <RevealPresence visible={!!result} unmountOnExit>
            <div role="status" className={styles.section}>
              {result && <>
                <Text style={{ color: tokens.colorStatusSuccessForeground1 }}>
                  已发送 {result.sent_files.length} 个文件{result.sent_files.length > 0 && `：${result.sent_files.join("、")}`}
                </Text>
                {!!result.failed_files.length && <Text style={{ color: tokens.colorStatusDangerForeground1 }}>
                  发送失败 {result.failed_files.length} 个文件：{result.failed_files.join("、")}
                </Text>}
              </>}
            </div>
          </RevealPresence>
        </div>
      </div>

      <div className={styles.section}>
        <Subtitle1>已接收文件</Subtitle1>
        {!received.length && <Text className={styles.empty}>暂无接收记录</Text>}
        <RevealPresence visible={received.length > 0} unmountOnExit>
          <div>
            <div className={styles.record}>
              {["文件名", "来源设备", "大小", "保存路径"].map((title) =>
                <Text weight="semibold" key={title}>{title}</Text>)}
            </div>
            {received.map((file, i) => (
              <StaggerItem key={`${file.received_at_ms}-${file.saved_path}`} delay={Math.min(i * 25, 150)}>
                <div className={styles.record}>
                  <Text>{file.file_name}</Text>
                  <Text>{file.from_alias}</Text>
                  <Text>{formatSize(file.size)}</Text>
                  <Text>{file.saved_path}</Text>
                </div>
              </StaggerItem>
            ))}
          </div>
        </RevealPresence>
      </div>
    </div>
  );
}
