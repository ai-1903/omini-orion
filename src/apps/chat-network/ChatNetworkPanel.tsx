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
import DeleteButton from "../../components/DeleteButton";
import { type Ref, useEffect, useState } from "react";
import {
  Avatar, Badge, Button, Caption1, Card, Tab, TabList, Text, Title2, makeStyles, tokens,
} from "@fluentui/react-components";
import {
  Add20Regular, ArrowLeft20Regular, ArrowSync20Regular, Bot20Regular, Chat20Regular, Database20Regular, Desktop24Regular,
  Laptop24Regular, Globe20Regular, Phone24Regular, PhoneLaptop20Regular,
  Server24Regular, Share20Regular, Tablet24Regular,
} from "@fluentui/react-icons";
import { PageEnter, RevealPresence } from "../../components/Motion";
import { BRAND } from "../../lib/brand";
import { History } from "./History";
import { CreateAgent, Pair, avatarColor } from "./Setup";
import { Copy, Header, Modal, Row, useStyles } from "./shared";

import * as net from "../../lib/chatNet";
import { call, isTauri } from "../../lib/ipc";

const narrowScreen = "(max-width: 760px)";
const narrow = `@media ${narrowScreen}` as const;

/** Resolves an agent avatar image (data URL, absolute URL, or hub-relative path). */
function avatarSrc(avatarImage: string | null, consoleUrl: string | null): string | undefined {
  if (!avatarImage) return undefined;
  if (avatarImage.startsWith("data:") || avatarImage.startsWith("http://") || avatarImage.startsWith("https://")) {
    return avatarImage;
  }
  if (avatarImage.startsWith("/") && consoleUrl) {
    try { return new URL(avatarImage, consoleUrl).href; } catch { return undefined; }
  }
  return undefined;
}

const useWorkspaceStyles = makeStyles({
  page: {
    maxWidth: "1120px", margin: "0 auto", boxSizing: "border-box",
    padding: `${tokens.spacingVerticalXL} ${tokens.spacingHorizontalXXL}`,
    [narrow]: { padding: tokens.spacingHorizontalM },
  },
  banner: {
    display: "flex", flexDirection: "row", alignItems: "center", gap: "20px",
    padding: "24px 28px", marginBottom: tokens.spacingVerticalXL,
    [narrow]: { flexDirection: "column", alignItems: "stretch", padding: "16px" },
  },
  summary: { display: "grid", gap: "12px", minWidth: 0, flex: 1, overflowWrap: "anywhere" },
  metrics: { display: "flex", flexWrap: "wrap", gap: "8px 24px" },
  actions: {
    display: "flex", flexDirection: "column", gap: "8px", flexShrink: 0,
    [narrow]: { flexDirection: "row", flexWrap: "wrap" },
  },
  layout: {
    display: "flex", gap: tokens.spacingHorizontalXXL, alignItems: "flex-start",
    [narrow]: { flexDirection: "column", alignItems: "stretch", gap: "12px" },
  },
  nav: {
    width: "210px", flexShrink: 0,
    [narrow]: { width: "100%", overflowX: "auto", "& button": { paddingInline: "8px", flexShrink: 0 } },
  },
  main: { flex: 1, minWidth: 0 },
  card: {
    padding: "24px 28px", gap: "16px", overflowWrap: "anywhere",
    backgroundColor: tokens.colorNeutralBackground1,
    [narrow]: { padding: "16px" },
  },
});

export default function ChatNetworkPanel({ onBack, ref }: { onBack?: () => void; ref?: Ref<HTMLElement> }) {
  const styles = useWorkspaceStyles();
  const [compact, setCompact] = useState(() => window.matchMedia(narrowScreen).matches);
  useEffect(() => {
    const media = window.matchMedia(narrowScreen);
    const update = () => setCompact(media.matches);
    update();
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);
  const s = useStyles();
  const [section, navigate] = useState("devices");
  const {status,error} = net.useChatNet();
  const [failure, setFailure] = useState("");
  const [busy, setBusy] = useState(false);
  const [target, setTarget] = useState<net.ChatHubPeer>();
  const [peer, setPeer] = useState<net.ChatHubPeer>();
  const [scan, setScan] = useState<net.ChatHubPeer[]>();
  const [dialog, open] = useState<"pair"|"hubPair"|"create">();
  const close = () => { open(undefined); setPeer(undefined); };
  async function run(action: () => Promise<unknown>) {
    setBusy(true);
    setFailure("");
    try { await action(); }
    catch (e) { setFailure(net.chatError(e)); }
    finally { setBusy(false); }
  }
  if (!status) return <main className={styles.page}>
    <Text role="status">{error || "正在读取聊天网络状态…"}</Text>
    <Button onClick={onBack}>返回工作台</Button>
  </main>;
  const {running,devices,agents,versions,hubs} = status;
  const dev = window.location.port === "1420";
  const chatUrl = dev ? `${window.location.origin}/?window=omini-chat` : status.chatUrl;
  const consoleUrl = dev ? `${window.location.origin}/?window=chatnet-console` : status.consoleUrl;
  const primary = status.primaryHubName || hubs.find(h => h.isPrimary)?.name || "未设置";
  const conflicts = versions.filter(v => v.opType==="conflict" && !v.resolved).length;
  const discovered = scan?.filter(h => !h.isSelf && !hubs.some(p => p.hubId===h.hubId || (p.ip===h.ip && p.port===h.port)));

  return <main ref={ref} className={styles.page}>
    {(failure || error) && <Text role="alert" className={s.dangerIcon}>{failure || error}</Text>}
    <Card appearance="outline" className={styles.banner} style={{
      borderTop: `3px solid ${running ? tokens.colorBrandBackground : tokens.colorNeutralStroke1}`,
      backgroundColor: running ? tokens.colorBrandBackground2 : tokens.colorNeutralBackground1,
    }}>
      <div className={styles.summary}>
        <div className={s.row}>
          <Title2 as="h1">聊天网络</Title2>
          <Text className={s.muted}>{status.broadcastName}</Text>
          <Badge role="status" appearance="filled" color={running ? "brand" : "informative"}>
            {running ? "中枢运行中" : "已关闭"}
          </Badge>
        </div>
        <div className={s.row}>
          <Caption1 className={s.muted}>{status.storageDir} · SQLite</Caption1>
          {status.dbEncrypted && <Badge color="success" appearance="tint">SQLCipher 加密存储</Badge>}
          {!isTauri() && <Caption1 className={s.muted}>交互预览 · 刷新后重置</Caption1>}
          {running && consoleUrl && <div className={s.row}>
            <Button appearance="primary" icon={<Chat20Regular/>} disabled={!chatUrl} onClick={() => {
              if (!chatUrl) return;
              if (isTauri()) void run(() => call("open_external_url", { url: chatUrl }));
              else window.open(chatUrl, "_blank", "noopener,noreferrer");
            }}>打开 AI 聊天</Button>
            <Button icon={<Globe20Regular/>} onClick={() => {
              if (isTauri()) void run(() => call("open_external_url", { url: consoleUrl }));
              else window.open(consoleUrl, "_blank", "noopener,noreferrer");
            }}>打开网页控制台</Button>
            <span data-selectable="true" className={s.mono}>{consoleUrl}</span>
            <Copy label="复制控制台网址" value={consoleUrl}/>
          </div>}
        </div>
        <div className={styles.metrics}>
          <Text>已配对设备 <strong>{devices.length}</strong></Text>
          <Text>智能体 <strong>{agents.length}</strong></Text>
          <Text>待处理冲突 <strong className={conflicts ? s.dangerIcon : undefined}>{conflicts}</strong></Text>
          <Text>主中心 <strong>{primary}</strong></Text>
        </div>
        <RevealPresence visible={!running} unmountOnExit>
          <Caption1>设备连接和多中心同步已暂停。</Caption1>
        </RevealPresence>
      </div>
      <div className={styles.actions}>
        <Button appearance="primary" disabled={busy} onClick={() => {
          setScan(undefined);
          void run(running ? net.chatnetStop : net.chatnetStart);
        }}>{running ? "关闭聊天网络" : "开启聊天网络"}</Button>
        <Button appearance="subtle" icon={<ArrowLeft20Regular />} onClick={() => onBack?.()}>返回工作台</Button>
      </div>
    </Card>
    <div className={styles.layout}>
      <TabList aria-label="聊天网络" vertical={!compact} className={styles.nav} selectedValue={section} onTabSelect={(_,d) => navigate(String(d.value))}>
        <Tab value="devices" icon={<PhoneLaptop20Regular/>}>设备</Tab>
        <Tab value="agents" icon={<Bot20Regular/>}>智能体</Tab>
        <Tab value="data" icon={<Database20Regular/>}>数据 {!!conflicts && <Badge size="small" color="danger">{conflicts}</Badge>}</Tab>
        <Tab value="hubs" icon={<Share20Regular/>}>多中心</Tab>
      </TabList>
      <PageEnter key={section}>
        <div className={styles.main}><Card appearance="outline" className={styles.card}>
          {section==="devices" && <>
            <Header title="设备" hint={`管理已配对的 ${BRAND.ominiChatNet.chatProductName} 客户端和加密连接。`}>
              <Button appearance="primary" disabled={!running} icon={<Add20Regular/>} onClick={() => open("pair")}>添加设备</Button>
            </Header>
            {!devices.length && <Text>暂无已配对设备。</Text>}
            {devices.map((d,i) => {
              const writer = d.lockedAgentName || agents.find(a => a.lockedByDeviceId===d.deviceId)?.name;
              const Icon = ({phone:Phone24Regular,laptop:Laptop24Regular,tablet:Tablet24Regular} as Record<string,typeof Phone24Regular>)[d.deviceType] || Desktop24Regular;
              const online = running && d.online;
              return <Row key={d.deviceId} index={i}>
                <div className={s.icon}><Icon/></div>
                <div className={s.stack}>
                  <div className={s.row}>
                    <Text weight="semibold">{d.name}</Text>
                    <Badge appearance="tint" color={online ? "success":"informative"}>{online ? "在线":"离线"}</Badge>
                    {writer && <Badge appearance="tint">正在写入 · {writer}</Badge>}
                  </div>
                  <Caption1 className={s.muted}>设备 ID <span className={s.mono}>{d.deviceId}</span> · IP 地址 {d.ip} · MAC 地址 {d.mac}</Caption1>
                </div>
                <DeleteButton size="small" disabled={busy} message={`确定移除设备「${d.name}」吗？`}
                  onConfirm={() => run(() => net.chatnetRemoveDevice(d.deviceId))}>移除</DeleteButton>
              </Row>;
            })}
          </>}
          {section==="agents" && <>
            <Header title="智能体" hint="每个智能体独立存储，同一时间只允许一台设备写入。">
              <Button appearance="primary" icon={<Add20Regular/>} onClick={() => open("create")}>新建智能体</Button>
            </Header>
            {!agents.length && <Text>暂无智能体。</Text>}
            {agents.map((a,i) => {
              const owner = a.lockedByDeviceName || a.lockedByDeviceId;
              const imageSrc = avatarSrc(a.avatarImage, status.consoleUrl);
              return <Row key={a.uuid} index={i}>
                <Avatar name={a.name} initials={a.avatarText} color={avatarColor(a.avatarColor)} size={40}
                  image={imageSrc ? {src: imageSrc} : undefined}/>
                <div className={s.stack}>
                  <div className={s.row}><Text weight="semibold">{a.name}</Text><Badge color="informative" appearance="outline">独立存储</Badge></div>
                  {a.description && <Caption1 className={s.muted}>{a.description}</Caption1>}
                  <div className={s.row}><span className={s.mono}>{a.uuid}</span><Copy label="复制 UUID" value={a.uuid}/></div>
                  <div className={s.row}><Caption1>TCP 互斥锁</Caption1>
                    <Badge appearance="tint" color={owner ? "brand":"success"}>{owner ? `已锁定 · 由 ${owner} 占用`:"空闲"}</Badge>
                  </div>
                </div>
                {owner && <Button size="small" disabled={busy} onClick={() => run(() => net.chatnetReleaseLock(a.uuid))}>强制释放锁</Button>}
              </Row>;
            })}
          </>}
          {section==="data" && <History versions={versions}/>}
          {section==="hubs" && <>
            <Header title="多中心" hint={`只有主中心直接与 ${BRAND.ominiChatNet.chatProductName} 客户端通信。`}>
              <Button icon={<ArrowSync20Regular/>} disabled={!running || busy}
                onClick={() => run(async () => setScan(await net.chatnetScanHubs()))}>扫描局域网中枢</Button>
              <Button appearance="primary" disabled={!running} icon={<Add20Regular/>} onClick={() => open("hubPair")}>配对中枢</Button>
            </Header>
            <div className={s.row}>
              <Badge appearance="tint">当前主中心（客户端可信源）· {primary}</Badge>
              {discovered && running && <Caption1 role="status">已发现 {discovered.length} 个未配对中枢</Caption1>}
            </div>
            {running && discovered?.map(h => <div key={h.hubId} className={s.row}>
              <Text>{h.name} · {h.ip}:{h.port}</Text>
              <Button onClick={() => {setPeer(h); open("hubPair");}}>配对中枢</Button>
            </div>)}
            {hubs.map((h,i) => <Row key={h.hubId} index={i}>
              <div className={s.icon}><Server24Regular/></div>
              <div className={s.stack}>
                <div className={s.row}><Text weight="semibold">{h.name}</Text>
                  {h.isPrimary && <Badge color="brand" appearance="filled">主中心 · 可信源</Badge>}
                </div>
                <Caption1 className={s.muted}>{h.ip}:{h.port} · {!running ? "同步已暂停" : !h.connected ? "已断开" :
                  `${h.syncStatus==="syncing" ? "同步中" : h.syncStatus==="offline" ? "离线" : "已同步"}${h.latencyMs == null ? "" : " · 延迟 "+h.latencyMs+" 毫秒"}`}</Caption1>
              </div>
              {!h.isPrimary && <Button size="small" disabled={busy || !running || !h.connected} onClick={() => setTarget(h)}>设为主中心</Button>}
            </Row>)}
          </>}
        </Card></div>
      </PageEnter>
    </div>
    {(dialog==="pair" || dialog==="hubPair") && <Pair peer={peer} port={status.port} hub={dialog==="hubPair"} close={close}/>}
    {dialog==="create" && <CreateAgent close={close}/>}
    {target!==undefined && <Modal title="切换主中心" close={() => setTarget(undefined)} actions={<>
      <Button onClick={() => setTarget(undefined)}>取消</Button>
      <Button appearance="primary" onClick={() => {void run(() => net.chatnetSetPrimaryHub(target.hubId)); setTarget(undefined);}}>确认切换</Button>
    </>}>确定将「{target.name}」设为主中心吗？只有主中心直接与 {BRAND.ominiChatNet.chatProductName} 客户端通信。</Modal>}
  </main>;
}
