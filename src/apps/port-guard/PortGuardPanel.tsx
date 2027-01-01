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
import { useCallback, useEffect, useRef, useState } from "react";
import {
  Badge,
  Button,
  Input,
  Switch,
  Table,
  TableBody,
  TableCell,
  TableHeader,
  TableHeaderCell,
  TableRow,
  Text,
} from "@fluentui/react-components";
import { ArrowClockwise20Regular, Search20Regular } from "@fluentui/react-icons";
import DeleteButton from "../../components/DeleteButton";
import { Choice, Problem, useToolStyles } from "../../components/ToolControls";
import { call, errorText } from "../../lib/ipc";

type Listener = {
  port: number;
  protocol: string;
  pid: number;
  processName: string;
  localAddr: string;
  state: string;
};
const keyOf = (r: Listener) => JSON.stringify([r.pid, r.processName, r.protocol, r.localAddr, r.port]);

export default function PortGuardPanel() {
  const s = useToolStyles();
  const [rows, setRows] = useState<Listener[]>([]);
  const [query, setQuery] = useState("");
  const [protocol, setProtocol] = useState("全部");
  const [auto, setAuto] = useState(false);
  const [error, setError] = useState("");
  const [killError, setKillError] = useState("");
  const [busy, setBusy] = useState(false);
  const pending = useRef(false);
  const refresh = useCallback(async (target?: Listener) => {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    try {
      const list = () => call<Listener[]>("port_guard_list");
      let current = await list();
      if (target) {
        setKillError("");
        // Recheck ownership after the confirmation delay.
        if (!current.some((r) => keyOf(r) === keyOf(target)))
          setKillError("端口占用已变化，已取消操作。");
        else {
          try {
            await call("port_guard_kill", { pid: target.pid });
          } catch (e) {
            setKillError(errorText(e));
          }
          current = await list();
        }
      }
      setRows([...new Map(current.map((r) => [keyOf(r), r])).values()].sort((a, b) => a.port - b.port));
      setError("");
    } catch (e) {
      setError(errorText(e));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }, []);
  useEffect(() => {
    void refresh();
  }, [refresh]);
  useEffect(() => {
    if (auto) {
      const timer = setInterval(() => void refresh(), 5000);
      return () => clearInterval(timer);
    }
  }, [auto, refresh]);
  const needle = query.trim().toLowerCase();
  const filtered = rows.filter(
    (r) =>
      (protocol === "全部" || protocol === r.protocol.toUpperCase()) &&
      [r.port, r.pid, r.processName, r.localAddr].some((v) => String(v).toLowerCase().includes(needle)),
  );
  return (
    <div className={s.stack}>
      <div className={s.row}>
        <Input
          aria-label="搜索端口"
          style={{ flex: "1 1 240px" }}
          contentBefore={<Search20Regular />}
          placeholder="搜索端口、进程名、PID 或地址"
          value={query}
          onChange={(_, d) => setQuery(d.value)}
        />
        <Choice
          label="协议"
          width="112px"
          value={protocol}
          options={["全部", "TCP", "UDP"]}
          onChange={setProtocol}
        />
        <Button icon={<ArrowClockwise20Regular />} disabled={busy} onClick={() => void refresh()}>
          刷新
        </Button>
        <Switch label="每 5 秒自动刷新" checked={auto} onChange={(_, d) => setAuto(d.checked)} />
      </div>
      <Problem message={error || killError} />
      <div style={{ overflowX: "auto" }}>
        <Table aria-label="监听端口" className={s.table}>
          <TableHeader>
            <TableRow>
              {["端口", "协议", "进程名", "PID", "监听地址", "操作"].map((h, i) => (
                <TableHeaderCell key={h} style={{ width: ["10%", "11%", "24%", "12%", "", "116px"][i] }}>
                  {h}
                </TableHeaderCell>
              ))}
            </TableRow>
          </TableHeader>
          <TableBody>
            {filtered.map((r) => (
              <TableRow key={keyOf(r)}>
                <TableCell>{r.port}</TableCell>
                <TableCell>
                  <Badge
                    appearance="tint"
                    color={r.protocol.toUpperCase() === "TCP" ? "brand" : "informative"}
                  >
                    {r.protocol}
                  </Badge>
                </TableCell>
                <TableCell>{r.processName || "未知进程"}</TableCell>
                <TableCell>{r.pid ?? "—"}</TableCell>
                <TableCell className={s.mono}>{r.localAddr}</TableCell>
                <TableCell>
                  <DeleteButton
                    disabled={busy || !(r.pid > 1)}
                    message={`确定终止「${r.processName || "未知进程"}」（PID ${r.pid}）以释放 ${r.protocol} 端口 ${r.port} 吗？该进程的其他服务也会停止，未保存的数据可能丢失。`}
                    onConfirm={() => void refresh(r)}
                  >
                    释放端口
                  </DeleteButton>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
      {!filtered.length && !error && (
        <Text align="center">{busy ? "正在读取监听端口…" : "没有匹配的监听端口"}</Text>
      )}
    </div>
  );
}
