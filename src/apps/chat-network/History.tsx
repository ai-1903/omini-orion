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
import { Badge, Button, Caption1, Text, ToggleButton } from "@fluentui/react-components";
import { actorLabel, chatError, chatnetOpenDiffWindow, chatnetRequestDelete, type ChatVersion } from "../../lib/chatNet";
import { isTauri } from "../../lib/ipc";
import { ConflictDiff } from "./DiffWindowView";
import { Header, Modal, Row, useStyles } from "./shared";

const operations:Record<string,string> = {
  create:"新建",modify:"修改",ai_revision:"AI 修订",delete_authorized:"已授权删除",edit:"修改",update:"修改",ai:"AI 修订",remove:"删除",delete:"删除",merge:"合并",resolve:"解决冲突",
};
const summaries: Record<string,string> = {
  "Concurrent edit conflict":"多台设备同时编辑，产生冲突",
  "Conflict resolved: kept local change":"已保留本地修改",
  "Conflict resolved: kept remote change":"已采用远端修改",
  "Conflict resolved: AI revision":"已提交 AI 修订版本",
};
function summaryLabel(value:string) {
  return Object.hasOwn(summaries,value) ? summaries[value] : value.replace(/^Delete authorized: /,"已授权删除 · ");
}
const pending = (v:ChatVersion) => v.opType==="conflict" && !v.resolved;

export function History({versions}: {versions: ChatVersion[]}) {
  const s = useStyles();
  const [only,filter] = useState(false);
  const [selected,select] = useState<ChatVersion>();
  const [records,showRecords] = useState(false);
  const [error,setError] = useState("");
  const rows = only ? versions.filter(pending) : versions;
  const request = versions.find(v => v.opType==="remove");
  const audit = versions.filter(v => /mcp|ai/i.test(v.actor));
  async function compare(v:ChatVersion) {
    setError("");
    if (!isTauri()) return select(v);
    try { await chatnetOpenDiffWindow(v.versionId); }
    catch (e) { setError(chatError(e)); }
  }
  return <>
    <Header title="同步版本" hint="AI 仅追加新版本，历史内容保持不变。">
      {[false,true].map(value => <ToggleButton key={String(value)} shape="circular" checked={only===value}
        onClick={() => filter(value)}>{value ? "仅看冲突" : "全部版本"}</ToggleButton>)}
    </Header>
    <div className={s.row}>
      <Button size="small" onClick={() => showRecords(true)}>MCP 操作记录</Button>
      {!isTauri() && request && <Button size="small" onClick={() =>
        chatnetRequestDelete(request.agentUuid,`版本 v${request.versionId}`,"AI (MCP)").catch(e => setError(chatError(e)))}>
        模拟 AI 删除授权
      </Button>}
    </div>
    {error && <Text role="alert" className={s.dangerIcon}>{error}</Text>}
    {!rows.length && <Text>{only ? "暂无待处理冲突。" : "暂无同步版本。"}</Text>}
    {rows.map((v,i) => <Row key={v.versionId} index={i} onClick={pending(v) ? () => compare(v) : undefined}>
      <Text weight="semibold" className={s.mono} title={v.versionId}>v{v.versionId.slice(0,8)}</Text>
      <div className={s.stack}>
        <div className={s.row}><Text weight="semibold">{v.agentName}</Text>
          <Badge color={pending(v) ? "danger" : "informative"}>
            {pending(v) ? "冲突" : v.opType==="conflict" ? "已解决" : operations[v.opType] || "修订"}
          </Badge>
        </div>
        <Caption1 className={s.muted}>{new Date(v.createdAtMs).toLocaleString("zh-CN")} · {actorLabel(v.actor)} {summaryLabel(v.summary)}</Caption1>
      </div>
      {pending(v) && <Button onClick={e => { e.stopPropagation(); void compare(v); }}>查看差异</Button>}
    </Row>)}
    {records && <Modal title="MCP 操作记录" close={() => showRecords(false)} actions={<Button onClick={() => showRecords(false)}>完成</Button>}>
      {!audit.length && <Text>暂无记录。</Text>}
      {audit.map(v => <p key={v.versionId}>v{v.versionId} · {v.agentName} · {new Date(v.createdAtMs).toLocaleString("zh-CN")}<br/>
        {summaryLabel(v.summary) || operations[v.opType] || "修订"}</p>)}
    </Modal>}
    {selected && <Modal wide title="版本冲突对比" close={() => select(undefined)}>
      <ConflictDiff version={selected}/>
    </Modal>}
  </>;
}
