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
import { useEffect, useState } from "react";
import { Badge, Button, Field, Input, Subtitle1, Text, Textarea, tokens } from "@fluentui/react-components";
import { Copy20Regular } from "@fluentui/react-icons";
import { call, isTauri } from "../../lib/ipc";
import { BRAND } from "../../lib/brand";

interface McpStatus {
  running: boolean;
  endpoint: string;
  port: number;
  tool_count: number;
  tools: string[];
}

const row = { display: "flex", flexWrap: "wrap", alignItems: "center", gap: 10 } as const;

export default function McpPanel() {
  const [status, setStatus] = useState<McpStatus>();
  const [port, setPort] = useState("19317");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [offline, setOffline] = useState(false);
  const [feedback, setFeedback] = useState("");
  const running = status?.running;
  const valid = /^\d+$/.test(port) && Number(port) > 0 && Number(port) <= 65535;
  const endpoint = running ? status.endpoint : valid ? `http://127.0.0.1:${Number(port)}/mcp` : "";
  const config = endpoint ? JSON.stringify({
    mcpServers: { [BRAND.product.name.toLowerCase().replaceAll(" ", "-")]: { type: "http", url: endpoint } },
  }, null, 2) : "";

  useEffect(() => {
    if (!isTauri() || busy) return;
    let active = true;
    let timer: number;
    async function refresh() {
      try {
        const next = await call<McpStatus>("mcp_status");
        if (!active) return;
        setStatus(next);
        if (next.running) setPort(String(next.port));
        setOffline(false);
      } catch {
        if (active) setOffline(true);
      } finally {
        if (active) timer = window.setTimeout(refresh, 3000);
      }
    }
    void refresh();
    return () => { active = false; clearTimeout(timer); };
  }, [busy]);

  async function toggle() {
    setBusy(true);
    setError("");
    try {
      if (running) {
        await call<void>("mcp_stop");
        setStatus(undefined);
      } else {
        const next = await call<McpStatus>("mcp_start", { port: Number(port) });
        setStatus(next);
        setPort(String(next.port));
      }
    } catch {
      setError(running ? "停止服务失败，请重试。" : "启动失败，请检查端口是否已被占用。");
    } finally {
      setBusy(false);
    }
  }

  async function copy(value: string, label: string) {
    try {
      await navigator.clipboard.writeText(value);
      setFeedback(`${label}已复制`);
    } catch {
      setFeedback("复制失败，请选中内容手动复制。");
    }
  }

  return (
    <div style={{ display: "grid", gridTemplateColumns: "minmax(0, 1fr)", gap: 18 }}>
      <div style={row}>
        <Subtitle1>本地服务</Subtitle1>
        <Badge appearance="tint" color={running && !offline ? "success" : "informative"}>
          {offline ? "状态未知" : running ? "运行中" : !status && isTauri() ? "正在读取…" : "未启动"}
        </Badge>
      </div>
      <div style={{ ...row, alignItems: "end" }}>
        <Field label="端口" validationMessage={valid ? undefined : "请输入 1 至 65535 之间的整数"}>
          <Input value={port} inputMode="numeric" disabled={busy || running}
            onChange={(_, d) => { setPort(d.value); setFeedback(""); }} />
        </Field>
        <Button appearance={running ? "secondary" : "primary"} onClick={toggle}
          disabled={!status || offline || busy || (!running && !valid)}>
          {running ? "停止服务" : "启动 MCP 服务器"}
        </Button>
      </div>
      {!isTauri() && <Text>请在桌面版中启动服务并查看可用工具。</Text>}
      {(error || offline) && <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
        {error || "无法读取服务状态，正在重试。"}
      </Text>}
      <Field label="服务地址">
        <Input readOnly value={endpoint} contentAfter={
          <Button appearance="subtle" size="small" icon={<Copy20Regular />} disabled={!endpoint}
            onClick={() => copy(endpoint, "地址")}>复制地址</Button>
        } />
      </Field>
      <div style={row}>
        <Subtitle1>AI 客户端配置</Subtitle1>
        <Button size="small" icon={<Copy20Regular />} disabled={!config} onClick={() => copy(config, "配置")}>复制配置</Button>
        <Text role="status">{feedback}</Text>
      </div>
      <Textarea aria-label="MCP 配置" readOnly value={config} rows={8} style={{ fontFamily: tokens.fontFamilyMonospace }} />
      <Text>仅允许本机连接。客户端可调用文件操作等工具，请只连接你信任的客户端。</Text>
      {status && <div style={row}>
        <Subtitle1>可用工具</Subtitle1><Badge appearance="tint">{status.tool_count}</Badge>
        {status.tools.map(tool => <Badge key={tool} appearance="outline" color="informative">{tool}</Badge>)}
      </div>}
    </div>
  );
}
