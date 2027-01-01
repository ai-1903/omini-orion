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
import { useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { call, errorText, isTauri } from "./ipc";
import { BRAND } from "./brand";
import { invites } from "../apps/chat-network/invites";

export interface ChatDevice {
  deviceId: string; name: string; deviceType: string; ip: string; mac: string;
  online: boolean; lockedAgentName: string | null; pairedAtMs: number;
}
export interface ChatAgent {
  uuid: string; name: string; avatarText: string; avatarColor: string;
  systemPrompt: string; modelName: string; lockedByDeviceId: string | null;
  lockedByDeviceName: string | null; lockExpiresAtMs: number | null; createdAtMs: number;
  description: string; avatarImage: string | null; providerId: string | null; modelId: string | null;
}
export interface ChatVersion {
  versionId: string; parentId: string | null; agentUuid: string; agentName: string;
  opType: string; actor: string; summary: string; localContent: string | null;
  remoteContent: string | null; resolved: boolean; createdAtMs: number;
}
export interface ChatHubPeer {
  hubId: string; name: string; ip: string; port: number; isSelf: boolean;
  isPrimary: boolean; connected: boolean; syncStatus: string; latencyMs: number;
}
export interface ChatInvite {
  code: string; qrSvg: string; expiresAtMs: number; kind: "device" | "hub";
}
export interface PendingDeleteAuth {
  requestId: string; agentUuid: string; agentName: string; targetSummary: string;
  requestedBy: string; createdAtMs: number;
}
export interface ChatNetStatus {
  running: boolean; broadcastName: string; storageDir: string; dbEncrypted: boolean;
  consoleUrl: string | null; chatUrl: string | null; port: number; primaryHubName: string;
  devices: ChatDevice[]; agents: ChatAgent[]; versions: ChatVersion[];
  hubs: ChatHubPeer[]; pendingDeletes: PendingDeleteAuth[];
}
export type Strategy = "local" | "remote" | "ai";
type AgentInput = Pick<ChatAgent, "name" | "avatarText" | "avatarColor" | "description" | "avatarImage" | "providerId" | "modelId" | "modelName">;

export function actorLabel(actor:string) {
  if (actor === "ai:mcp") return "AI (MCP)";
  if (actor === "hub:local") return "本机中枢";
  return actor.replace(/^client:/, "客户端 · ");
}

export function chatError(e:unknown) {
  const message = errorText(e);
  if (/invalid or expired/i.test(message)) return "邀请码无效或已过期，请重新获取。";
  if (/already resolved/i.test(message)) return "此冲突已解决，请刷新版本记录。";
  if (/not running/i.test(message)) return "请先开启聊天网络。";
  if (/timeout|timed out/i.test(message)) return "连接超时，请检查网络和中枢地址。";
  return /[一-龥]/.test(message) ? message : "聊天网络操作失败，请检查中枢状态后重试。";
}

const unlocked = { lockedByDeviceId: null, lockedByDeviceName: null, lockExpiresAtMs: null };
function previewState(): ChatNetStatus {
  const now = Date.now();
  const agents = ["工作助理", "灵感笔记", "旅行规划师"].map((name,i) => ({
    uuid: crypto.randomUUID(), name, avatarText: name.slice(0,2), avatarColor: ["blue","purple","teal"][i],
    systemPrompt: "", modelName: "", createdAtMs: now, ...unlocked,
    description: ["帮你整理日程与待办的工作伙伴。", "随时记录闪现的灵感。", "为你规划轻松愉快的旅程。"][i],
    avatarImage: null, providerId: null, modelId: null,
    ...(!i && {lockedByDeviceId:"dev-1", lockedByDeviceName:"iPhone", lockExpiresAtMs:now+600000}),
  }));
  return {
    running:true, broadcastName:BRAND.ominiChatNet.name, storageDir:"~/Documents/"+BRAND.ominiChatNet.chatProductName,
    port:9501, dbEncrypted:true, consoleUrl:new URL("?preview=chatnet", window.location.href).href,
    chatUrl:new URL("?preview=chat", window.location.href).href, primaryHubName:"本机中枢", pendingDeletes:[],
    devices:["iPhone","工作室电脑","平板电脑"].map((name,i) => ({
      name, deviceId:"dev-"+(i+1), deviceType:["phone","desktop","tablet"][i], online:i!==2,
      ip:"192.168.1.2"+i, mac:"DA:62:91:7B:05:1"+i, lockedAgentName:i ? null : agents[0].name, pairedAtMs:now,
    })),
    hubs:["本机中枢","工作室中枢"].map((name,i) => ({
      name, hubId:String(i), ip:"192.168.1.1"+i, port:9501, isSelf:!i, isPrimary:!i,
      connected:true, syncStatus:"已同步", latencyMs:i*3,
    })),
    agents, versions:["conflict","ai","edit","remove","conflict","create"].map((opType,i) => ({
      versionId:String(14-i), parentId:null, agentUuid:agents[i%3].uuid, agentName:agents[i%3].name,
      opType, actor:i%2 ? "MCP" : "客户端", summary:"", resolved:opType!=="conflict", createdAtMs:now-i*600000,
      localContent:i ? "按主题归档笔记。" : "每周一 09:00 发布项目周报。",
      remoteContent:i ? "按日期归档笔记。" : "每周五 17:00 发布项目周报。",
    })),
  };
}

let preview: ChatNetStatus;
let inviteIndex = 0;
let snapshot: {status?: ChatNetStatus; error?: string} = {};
const subscribers = new Set<() => void>();
let generation = 0;
function publish(next: typeof snapshot) {
  generation++;
  snapshot = next;
  subscribers.forEach(fn => fn());
}
export async function chatnetStatus(): Promise<ChatNetStatus> {
  return isTauri() ? call<ChatNetStatus>("chatnet_status") : (preview ??= previewState());
}
async function refresh() {
  const ticket = generation;
  try {
    const status = await chatnetStatus();
    if (ticket === generation) publish({status:{...status}});
  } catch (e) {
    if (ticket === generation) publish({...snapshot, error:chatError(e)});
  }
}
let stop: () => void;
function subscribe(fn: () => void) {
  subscribers.add(fn);
  if (subscribers.size === 1 || isTauri()) void refresh();
  if (subscribers.size === 1) {
    const timer = isTauri() ? window.setInterval(refresh,2500) : undefined;
    let active = true;
    const listener = isTauri() && listen<PendingDeleteAuth>("chatnet-delete-request", ({payload}) => {
      if (!active) return;
      const status = snapshot.status;
      if (!status) return void refresh();
      if (!status.pendingDeletes.some(r => r.requestId === payload.requestId))
        publish({status:{...status,pendingDeletes:[...status.pendingDeletes,payload]}});
    }).catch(() => undefined);
    stop = () => {
      active = false;
      window.clearInterval(timer);
      if (listener) void listener.then(dispose => dispose?.());
    };
  }
  return () => { subscribers.delete(fn); if (!subscribers.size) stop(); };
}
export const useChatNet = () => useSyncExternalStore(subscribe, () => snapshot);

function isStatus(value:unknown): value is ChatNetStatus {
  return !!value && typeof value === "object" && "pendingDeletes" in value && "running" in value;
}

async function mutate<T>(command:string, args:Record<string, unknown>, simulate:(state:ChatNetStatus)=>T): Promise<T> {
  const result = isTauri() ? await call<T>(command,args) : simulate(preview ??= previewState());
  if (isStatus(result))
    publish({status:{...result}});
  else await refresh();
  return result;
}
export const chatnetStart = (port:number|null = null) => mutate("chatnet_start",{port},s => {
  s.running = true;
  s.port = port ?? s.port;
  s.consoleUrl = new URL("?preview=chatnet", window.location.href).href;
  s.chatUrl = new URL("?preview=chat", window.location.href).href;
  return s;
});
function unlock(s:ChatNetStatus, uuid:string) {
  s.agents = s.agents.map(a => a.uuid === uuid ? {...a,...unlocked} : a);
  s.devices = s.devices.map(d => ({...d,lockedAgentName:s.agents.find(a => a.lockedByDeviceId===d.deviceId)?.name ?? null}));
  return s;
}
export const chatnetStop = () => mutate("chatnet_stop",{},s => {
  s.running = false;
  s.consoleUrl = null;
  s.chatUrl = null;
  s.agents.forEach(a => unlock(s,a.uuid));
});
export async function chatnetCreateInvite(kind:ChatInvite["kind"]): Promise<ChatInvite> {
  if (isTauri()) return call("chatnet_create_invite",{kind});
  const {rows,code} = invites[inviteIndex++ % invites.length];
  const path = rows.map((row,y) => [...row].map((bit,x) => bit==="1" ? `M${x} ${y}h1v1h-1z` : "").join("")).join("");
  return {kind,code,expiresAtMs:Date.now()+300000,
    qrSvg:`<svg xmlns="http://www.w3.org/2000/svg" viewBox="-3 -3 29 29"><rect x="-3" y="-3" width="29" height="29" fill="white"/><path d="${path}"/></svg>`};
}
export const chatnetPairHub = (ip:string,port:number,code:string) => mutate("chatnet_pair_hub",{ip,port,code},s => {
  const hub = {hubId:crypto.randomUUID(),name:"远程中枢",ip,port,isSelf:false,isPrimary:false,connected:true,syncStatus:"同步中",latencyMs:8};
  s.hubs = [...s.hubs,hub];
  return hub;
});
export function previewDevice() {
  if (isTauri()) return;
  preview.devices = [...preview.devices,{deviceId:crypto.randomUUID(),name:"新设备",deviceType:"phone",ip:"192.168.1.52",
    mac:"DA:62:91:7B:05:52",online:true,lockedAgentName:null,pairedAtMs:Date.now()}];
  void refresh();
}
export const chatnetRemoveDevice = (deviceId:string) => mutate("chatnet_remove_device",{deviceId},s => {
  s.devices = s.devices.filter(d => d.deviceId!==deviceId);
  s.agents.filter(a => a.lockedByDeviceId===deviceId).forEach(a => unlock(s,a.uuid));
  return s;
});
export const chatnetCreateAgent = (input:AgentInput) => mutate("chatnet_create_agent",input,s => {
  const agent: ChatAgent = {...input,systemPrompt:"",...unlocked,uuid:crypto.randomUUID(),createdAtMs:Date.now()};
  s.agents = [agent,...s.agents];
  return agent;
});
export const chatnetUpdateAgent = (input:Pick<ChatAgent,"uuid"|"name"|"systemPrompt"|"modelName">) =>
  mutate("chatnet_update_agent",input,s => {
    const agent = {...s.agents.find(a => a.uuid===input.uuid)!,...input};
    s.agents = s.agents.map(a => a.uuid===input.uuid ? agent : a);
    return agent;
  });
export const chatnetReleaseLock = (agentUuid:string) => mutate("chatnet_release_lock",{agentUuid},s => unlock(s,agentUuid));
export const chatnetResolveConflict = (versionId:string,strategy:Strategy) =>
  mutate("chatnet_resolve_conflict",{versionId,strategy},s => {
    const source = s.versions.find(v => v.versionId===versionId);
    if (!source || source.resolved) throw new Error("冲突不存在或已解决。");
    const version = {...source,versionId:String(Number(s.versions[0].versionId)+1),parentId:versionId,resolved:true,
      actor:strategy==="ai" ? "MCP" : "本机",opType:strategy==="ai" ? "ai" : "edit",createdAtMs:Date.now(),
      localContent:strategy==="local" ? source.localContent : strategy==="remote" ? source.remoteContent :
        [source.localContent,source.remoteContent].join("\n"),remoteContent:null,
      summary:({local:"已保留本地版本",remote:"已采用远端版本",ai:"已模拟合并"})[strategy]};
    s.versions = [version,...s.versions.map(v => v===source ? {...v,resolved:true} : v)];
    return version;
  });
export const chatnetSetPrimaryHub = (hubId:string) => mutate("chatnet_set_primary_hub",{hubId},s => {
  s.hubs = s.hubs.map(h => ({...h,isPrimary:h.hubId===hubId}));
  s.primaryHubName = s.hubs.find(h => h.isPrimary)?.name ?? "";
  return s;
});
export async function chatnetScanHubs():Promise<ChatHubPeer[]> {
  if (isTauri()) return call("chatnet_scan_hubs");
  preview ??= previewState();
  return [{...preview.hubs[0],name:"书房中枢",ip:"192.168.1.18",hubId:"study",isSelf:false,isPrimary:false,connected:false}];
}
export const chatnetRequestDelete = (agentUuid:string,targetSummary:string,requestedBy:string) =>
  mutate("chatnet_request_delete",{agentUuid,targetSummary,requestedBy},s => {
    const request = {agentUuid,targetSummary,requestedBy,requestId:crypto.randomUUID(),createdAtMs:Date.now(),
      agentName:s.agents.find(a => a.uuid===agentUuid)!.name};
    s.pendingDeletes = [...s.pendingDeletes,request];
    return request;
  });
export const chatnetRespondDelete = (requestId:string,approve:boolean) => mutate("chatnet_respond_delete",{requestId,approve},s => {
  s.pendingDeletes = s.pendingDeletes.filter(r => r.requestId!==requestId);
  return s;
});
export async function chatnetOpenDiffWindow(versionId:string):Promise<void> {
  if (isTauri()) return call("chatnet_open_diff_window",{versionId});
  window.open(`?window=chatnet-diff&versionId=${versionId}`,"_blank");
}
