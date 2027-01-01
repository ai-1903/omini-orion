import DeleteButton from "./DeleteButton";
import { useState } from "react";
import { Button, Card, Text } from "@fluentui/react-components";
import { Warning24Filled } from "@fluentui/react-icons";
import { actorLabel, chatError, chatnetRespondDelete, useChatNet, type PendingDeleteAuth } from "../lib/chatNet";
import { isTauri } from "../lib/ipc";
import { useStyles } from "../apps/chat-network/shared";
import { RevealPresence } from "./Motion";
import { headerHeight } from "./TopNavBar";

export default function DeleteAuthBanner() {
  const {status} = useChatNet();
  const requests = status?.pendingDeletes;
  const request = requests?.[0];
  return <RevealPresence visible={!!request} appear unmountOnExit>
    <aside style={{position:"fixed",top:headerHeight+12,left:16,zIndex:1101,width:"min(460px, calc(100vw - 32px))"}}>
      {request && <Authorization key={request.requestId} request={request} count={requests.length}/>}
    </aside>
  </RevealPresence>;
}

function Authorization({request,count}:{request:PendingDeleteAuth; count:number}) {
  const s = useStyles();
  const [busy,setBusy] = useState(false);
  const [error,setError] = useState("");
  async function respond(approve:boolean) {
    setBusy(true);
    try { await chatnetRespondDelete(request.requestId,approve); }
    catch (e) { setError(chatError(e)); setBusy(false); }
  }
  return <Card className={s.deleteBanner} role="alert" style={{padding:18,maxHeight:"75vh",overflowY:"auto",overflowWrap:"anywhere"}}>
    <div className={s.row}>
      <Warning24Filled className={s.dangerIcon}/>
      <Text weight="semibold">聊天网络删除授权（{count} 项待处理）</Text>
    </div>
    <Text>{actorLabel(request.requestedBy)} 请求删除智能体「{request.agentName}」中的以下内容</Text>
    <Text weight="semibold">{request.targetSummary}</Text>
    {!isTauri() && <Text>仅供预览，批准后不会删除数据。</Text>}
    {error && <Text className={s.dangerIcon}>{error}</Text>}
    <div className={s.row} style={{justifyContent:"flex-end"}}>
      <Button disabled={busy} appearance="secondary" onClick={() => respond(false)}>拒绝</Button>
      <DeleteButton disabled={busy} message={`确定批准删除「${request.agentName}」中的所列内容吗？`} onConfirm={() => respond(true)}>批准删除</DeleteButton>
    </div>
  </Card>;
}
