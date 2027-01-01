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
import { Button, Card, Text, Title2, tokens } from "@fluentui/react-components";
import { PageEnter } from "../../components/Motion";
import { chatError, chatnetResolveConflict, useChatNet, type ChatVersion, type Strategy } from "../../lib/chatNet";
import { useStyles } from "./shared";

const choices: Record<Strategy,string> = {
  local:"保留本地并提交新版本",
  remote:"采用远端并提交新版本",
  ai:"交由 AI (MCP) 合并为新版本",
};

export function ConflictDiff({version}: {version: ChatVersion}) {
  const s = useStyles();
  const [busy,setBusy] = useState(false);
  const [result,setResult] = useState<ChatVersion>();
  const [error,setError] = useState("");
  const {localContent,remoteContent,versionId} = version;
  async function resolve(strategy:Strategy) {
    setBusy(true);
    setError("");
    try { setResult(await chatnetResolveConflict(versionId,strategy)); }
    catch (e) { setError(chatError(e)); }
    finally { setBusy(false); }
  }

  const sides = [localContent,remoteContent].map(content => content?.split("\n") ?? []);
  const [left,right] = sides;
  let start = 0, end = 0;
  const limit = Math.min(left.length,right.length);
  while (start < limit && left[start] === right[start]) start++;
  while (start+end < limit && left.at(-1-end) === right.at(-1-end)) end++;

  return <>
    <Text>{version.agentName} · v{versionId} · {new Date(version.createdAtMs).toLocaleString("zh-CN")}</Text>
    <div className={s.diff}>
      {sides.map((lines,i) => <Card key={i} appearance="outline" style={{padding:18,minHeight:"36vh"}}>
        <Text weight="semibold">{i ? "远端版本" : "本地版本"}</Text>
        <pre style={{whiteSpace:"pre-wrap",overflowWrap:"anywhere",lineHeight:1.7,margin:0,userSelect:"text"}}>
          {lines.length ? lines.map((line,index) => <span key={index} style={{
            display:"block",minHeight:"1.7em",paddingInline:8,
            backgroundColor:index<start || index>=lines.length-end ? undefined :
              i ? tokens.colorStatusSuccessBackground1 : tokens.colorStatusDangerBackground1,
          }}>{line}</span>) : "暂无内容"}
        </pre>
      </Card>)}
    </div>
    {error && <Text role="alert" className={s.dangerIcon}>{error}</Text>}
    {result || version.resolved ? <Text role="status" weight="semibold" style={{color:tokens.colorStatusSuccessForeground1}}>
      {result ? `冲突已解决，已提交新版本 v${result.versionId}。` : "此冲突已解决。"}
    </Text> : <div className={s.row}>
      {(Object.keys(choices) as Strategy[]).map(strategy => <Button key={strategy} disabled={busy}
        appearance={strategy==="local" ? "primary" : "secondary"} onClick={() => resolve(strategy)}>
        {choices[strategy]}
      </Button>)}
    </div>}
  </>;
}

export default function DiffWindowView({versionId}:{versionId:string}) {
  const {status,error} = useChatNet();
  const version = status?.versions.find(v => String(v.versionId)===versionId && v.opType==="conflict");
  return <PageEnter>
    <main style={{padding:"clamp(16px, 4vw, 56px)",maxWidth:1440,margin:"auto",display:"grid",gap:16}}>
      <Title2 as="h1">版本冲突对比</Title2>
      {version ? <ConflictDiff version={version}/> :
        <Text role="status">{error || (status ? "未找到对应的冲突版本。" : "正在读取版本…")}</Text>}
    </main>
  </PageEnter>;
}
