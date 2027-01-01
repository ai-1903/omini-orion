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
import {
  Badge, Button, Caption1, Card, Spinner, Subtitle1, Text, makeStyles, tokens,
} from "@fluentui/react-components";
import { ArrowDownload24Regular, Document16Regular } from "@fluentui/react-icons";
import { formatSize, type OminiNet, type PendingTransfer } from "../lib/ominiNet";
import { errorText } from "../lib/ipc";
import { RevealPresence, StaggerItem } from "./Motion";
import { headerHeight } from "./TopNavBar";

const useStyles = makeStyles({
  anchor: {
    position: "fixed", top: `${headerHeight + 12}px`, right: "16px", zIndex: 1100,
    maxWidth: "400px", width: "calc(100vw - 32px)",
  },
  card: {
    padding: "16px", gap: "12px", maxHeight: `calc(100vh - ${headerHeight + 28}px)`, overflowY: "auto",
    borderTop: `3px solid ${tokens.colorBrandBackground}`, boxShadow: tokens.shadow28,
    overflowWrap: "anywhere",
  },
  row: { display: "flex", alignItems: "center", gap: "8px", flexWrap: "wrap" },
  sender: { maxWidth: "100%", height: "auto", whiteSpace: "normal", padding: "4px 8px" },
  files: {
    display: "grid", gap: "4px", padding: "10px", backgroundColor: tokens.colorNeutralBackground2,
    borderRadius: tokens.borderRadiusMedium,
  },
  file: { display: "flex", alignItems: "center", gap: "6px", minWidth: 0 },
  actions: { display: "flex", justifyContent: "flex-end", gap: "8px" },
});

type Props = Pick<OminiNet, "pending" | "respond">;

export default function IncomingTransferBanner({ pending, respond }: Props) {
  const styles = useStyles();
  const request = pending[0];
  return (
    <RevealPresence visible={!!request} appear unmountOnExit>
      <aside className={styles.anchor} aria-label="文件传输请求">
        {request && <RequestCard key={request.session_id} request={request}
          count={pending.length} respond={respond} />}
      </aside>
    </RevealPresence>
  );
}

function RequestCard({ request, count, respond }: {
  request: PendingTransfer;
  count: number;
  respond: Props["respond"];
}) {
  const styles = useStyles();
  const [busy, setBusy] = useState<boolean | null>(null);
  const [error, setError] = useState("");
  const { files, from_alias, from_ip, total_size, session_id } = request;

  async function submit(accept: boolean) {
    setBusy(accept);
    setError("");
    try {
      await respond(session_id, accept);
    } catch (e) {
      setError(`操作失败：${errorText(e)}`);
      setBusy(null);
    }
  }

  return (
    <StaggerItem>
      <Card className={styles.card}>
        <div role="status" className={styles.row}>
          <ArrowDownload24Regular color={tokens.colorBrandForeground1} />
          <Subtitle1>收到文件传输请求</Subtitle1>
          {count > 1 && <Caption1>共 {count} 条待处理</Caption1>}
        </div>
        <div className={styles.row}>
          <Badge appearance="tint" color="brand" className={styles.sender}>来自 {from_alias}</Badge>
          <Caption1>{from_ip}</Caption1>
        </div>
        <Text weight="semibold">共 {files.length} 个文件 · {formatSize(total_size)}</Text>
        <div className={styles.files}>
          {files.slice(0, 4).map(file => (
            <div key={file.id} className={styles.file}>
              <Document16Regular />
              <Text truncate wrap={false} title={file.file_name}>{file.file_name}</Text>
            </div>
          ))}
          {files.length > 4 && <Caption1>…及其他 {files.length - 4} 个文件</Caption1>}
        </div>
        {error && <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>{error}</Text>}
        <div className={styles.actions}>
          <Button appearance="secondary" disabled={busy !== null} onClick={() => submit(false)}
            icon={busy === false ? <Spinner size="tiny" /> : undefined}>拒绝</Button>
          <Button appearance="primary" disabled={busy !== null} onClick={() => submit(true)}
            icon={busy === true ? <Spinner size="tiny" /> : undefined}>接收</Button>
        </div>
      </Card>
    </StaggerItem>
  );
}
