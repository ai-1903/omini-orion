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
import { useState, useEffect } from "react";
import {
  Badge,
  Button,
  Image,
  MessageBar,
  Subtitle1,
  Table,
  TableBody,
  TableCell,
  TableHeader,
  TableHeaderCell,
  TableRow,
  Text,
} from "@fluentui/react-components";
import { CopyRegular } from "@fluentui/react-icons";
import { getCurrentWindow } from "@tauri-apps/api/window";
import DeleteButton from "../../components/DeleteButton";
import { call, errorText } from "../../lib/ipc";
import { formatSize } from "../../lib/ominiNet";
import "./compare.css";

type Session = {
  url: string;
  archiveName: string;
  archiveSize: number;
  running: boolean;
  logs: {
    timestampMs: number;
    remoteAddr: string;
    method: string;
    path: string;
    action: string;
    status: number;
  }[];
};
const actions: Record<string, string> = {
  page: "访问页面",
  download: "下载归档",
  rejected: "拒绝请求",
  error: "读取失败",
  notFound: "未找到",
};
export default function LanShareLiveWindow({ sessionId }: { sessionId: string }) {
  const [session, setSession] = useState<Session>();
  const [qr, setQr] = useState("");
  const [error, setError] = useState("");
  const [actionError, setActionError] = useState("");
  const [copied, setCopied] = useState(false);
  const [stopped, setStopped] = useState(false);
  const url = session?.url;
  useEffect(() => {
    if (stopped) return;
    let active = true,
      pending = false;
    async function poll() {
      if (pending) return;
      pending = true;
      try {
        const data = await call<Session>("lan_share_session_status", { sessionId });
        if (active) {
          setSession(data);
          setError("");
        }
      } catch (e) {
        if (active) setError(errorText(e));
      } finally {
        pending = false;
      }
    }
    void poll();
    const interval = setInterval(poll, 1500);
    return () => {
      active = false;
      clearInterval(interval);
    };
  }, [sessionId, stopped]);
  useEffect(() => {
    if (!url) return;
    let active = true;
    call<string>("qrcode_svg", { text: url, size: 180 })
      .then((svg) => {
        if (active) setQr("data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg));
      })
      .catch(() => {
        if (active) setActionError("二维码生成失败，请复制链接。");
      });
    return () => {
      active = false;
    };
  }, [url]);
  async function stop() {
    try {
      if (!stopped) {
        await call("lan_share_session_stop", { sessionId });
        setStopped(true);
      }
      await getCurrentWindow().close().catch(() => {
        window.close();
        setActionError("共享已停止。如果窗口仍然打开，请手动关闭。");
      });
    } catch (e) {
      setActionError(errorText(e));
    }
  }
  const running = session?.running && !stopped && !error;
  return (
    <div style={{ height: "100vh", display: "flex", flexDirection: "column" }}>
      <header className="orion-child-header">
        <Subtitle1 style={{ flex: 1 }}>Omini Net · 局域网打包共享</Subtitle1>
        <Badge color={running ? "success" : "informative"}>
          {stopped ? "已停止" : error ? "连接异常" : !session ? "连接中" : running ? "广播中" : "已停止"}
        </Badge>
        {stopped ? (
          <Button onClick={stop}>关闭</Button>
        ) : (
          <DeleteButton message="停止共享后，局域网链接将失效。确认停止并关闭窗口吗？" onConfirm={stop}>
            停止共享并关闭
          </DeleteButton>
        )}
      </header>
      <main style={{ overflow: "auto", padding: 20, overflowWrap: "anywhere" }}>
        {(error || actionError) && <MessageBar intent="error">{error || actionError}</MessageBar>}
        {session && (
          <>
            <div style={{ display: "flex", alignItems: "center", gap: 24, marginBottom: 20 }}>
              {qr && running && <Image width={156} height={156} src={qr} alt="扫码访问共享链接" />}
              <div style={{ display: "grid", gap: 10, justifyItems: "start" }}>
                <Subtitle1>{session.archiveName}</Subtitle1>
                <Text>{formatSize(session.archiveSize)}</Text>
                <code>{url}</code>
                <Button
                  appearance="primary"
                  icon={<CopyRegular />}
                  disabled={!running}
                  onClick={async () => {
                    try {
                      await navigator.clipboard.writeText(session.url);
                      setCopied(true);
                      setActionError("");
                    } catch {
                      setActionError("复制失败，请手动复制链接。");
                    }
                  }}
                >
                  {copied ? "已复制" : "复制链接"}
                </Button>
              </div>
            </div>
            <Subtitle1>访问与操作记录</Subtitle1>
            <Table size="small">
              <TableHeader>
                <TableRow>
                  {["时间", "来源 IP", "方法与路径", "操作", "状态"].map((h) => (
                    <TableHeaderCell key={h}>{h}</TableHeaderCell>
                  ))}
                </TableRow>
              </TableHeader>
              <TableBody>
                {[...session.logs].reverse().map((log, i) => (
                  <TableRow key={i}>
                    <TableCell>
                      {new Date(log.timestampMs).toLocaleTimeString("zh-CN", { hour12: false })}
                    </TableCell>
                    <TableCell>{log.remoteAddr.replace(/:\d+$/, "")}</TableCell>
                    <TableCell>
                      {log.method} {log.path}
                    </TableCell>
                    <TableCell>{actions[log.action] ?? log.action}</TableCell>
                    <TableCell>
                      <Badge color={log.status < 400 ? "success" : "danger"}>{log.status}</Badge>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
            {!session.logs.length && <p>暂无访问记录</p>}
          </>
        )}
      </main>
    </div>
  );
}
