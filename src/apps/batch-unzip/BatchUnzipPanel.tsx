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
import { useRef, useState } from "react";
import {
  Button,
  Field,
  Input,
  Table,
  TableBody,
  TableCell,
  TableHeader,
  TableHeaderCell,
  TableRow,
  Text,
  tokens,
} from "@fluentui/react-components";
import { FolderZip24Regular } from "@fluentui/react-icons";
import FilenameWorkbench, { exampleScan, type FilenameSliceRule, type UnzipScanResult } from "./FilenameWorkbench";
import PathPickerField from "../../components/PathPickerField";
import DropZone from "../../components/DropZone";
import { RevealPresence, StaggerItem } from "../../components/Motion";
import { call, errorText, isTauri } from "../../lib/ipc";

interface UnzipOutcome {
  archive: string;
  output_dir: string;
  password: string | null;
  extracted: number;
  error: string | null;
}

export default function BatchUnzipPanel() {
  const [dirs, setDirs] = useState<string[]>([]);
  const [outRoot, setOutRoot] = useState("");
  const [scan, setScan] = useState<UnzipScanResult | null>(null);
  const [scanning, setScanning] = useState(false);
  const [rules, setRules] = useState<FilenameSliceRule[]>([]);
  const revision = useRef(0);
  const [template, setTemplate] = useState("XXX{num}");
  const [start, setStart] = useState("0");
  const [end, setEnd] = useState("100");
  const [rows, setRows] = useState<UnzipOutcome[] | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  const dir = dirs[0] ?? "";
  const numeric = template.includes("{num}");
  const desktop = isTauri();

  async function scanDir() {
    const current = ++revision.current;
    setErr("");
    setScanning(true);
    setScan(null);
    setRules([]);
    try {
      const result = desktop
        ? await call<UnzipScanResult>("unzip_scan_dir", { dir: dir.trim() })
        : exampleScan;
      if (current === revision.current) setScan(result);
    } catch (e) {
      if (current === revision.current) setErr(errorText(e));
    } finally {
      if (current === revision.current) setScanning(false);
    }
  }

  async function run() {
    setErr("");
    setRows(null);
    setBusy(true);
    try {
      const res = await call<UnzipOutcome[]>("batch_unzip", {
        dir: dir.trim(),
        template,
        start: numeric ? Number(start) : 0,
        end: numeric ? Number(end) : 0,
        filenameRules: template.includes("{filename}") && rules.length ? rules : null,
        outRoot: outRoot.trim() || null,
      });
      setRows(res);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  const numberField = (label: string, value: string, set: (v: string) => void) => (
    <Field label={label} style={{ flex: 1, minWidth: 100, opacity: numeric ? 1 : 0.6 }}>
      <Input disabled={!numeric} value={value} onChange={(_, d) => set(d.value)} inputMode="numeric" />
    </Field>
  );

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div style={{ display: "flex", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div style={{ flex: "1 1 280px", minWidth: 0 }}>
          <DropZone
            label="压缩包所在文件夹"
            hint="选择包含 .zip 文件的文件夹"
            mode="folder"
            paths={dirs}
            onChange={next => {
              revision.current++;
              setDirs(next);
              setScan(null);
              setRules([]);
              setScanning(false);
              setRows(null);
              setErr("");
            }}
            manualPlaceholder="输入压缩包所在文件夹的路径"
          />
        </div>
      </div>
      <div style={{ display: "flex", alignItems: "flex-start", gap: 12, flexWrap: "wrap" }}>
        <Field
          label="密码模板"
          hint={"{num} 代表数字，{filename} 代表从文件名中提取的内容"}
          style={{ flex: 2, minWidth: 200 }}
        >
          <Input
            value={template}
            onChange={(_, d) => setTemplate(d.value)}
            placeholder="XXX{num}"
          />
        </Field>
        {numberField("起始数字", start, setStart)}
        {numberField("结束数字", end, setEnd)}
        <Button style={{ marginTop: 26 }} onClick={scanDir} disabled={busy || scanning || (desktop && !dir.trim())}>
          {scanning ? "正在扫描…" : "智能扫描"}
        </Button>
      </div>
      <RevealPresence visible={!!scan} unmountOnExit>
        <div>
          {scan && <FilenameWorkbench key={revision.current} scan={scan} rules={rules} onChange={setRules}
            template={template} start={start} onInsert={() => setTemplate(value => value + "{filename}")} />}
        </div>
      </RevealPresence>
      <PathPickerField label="解压到目录" mode="folder" value={outRoot} onChange={setOutRoot}
        placeholder="留空则解压到压缩包所在目录" disabled={busy} />
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        <Button
          appearance="primary"
          icon={<FolderZip24Regular />}
          onClick={run}
          disabled={busy || scanning || !dir.trim()}
        >
          {busy ? "正在解压…" : "批量解压"}
        </Button>
      </div>

      <RevealPresence visible={Boolean(err)} unmountOnExit>
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          {err}
        </Text>
      </RevealPresence>

      <RevealPresence visible={rows !== null && rows.length === 0} unmountOnExit>
        <Text>此文件夹中没有 .zip 文件。</Text>
      </RevealPresence>

      <RevealPresence visible={rows !== null && rows.length > 0} unmountOnExit>
        <div>
          {rows && rows.length > 0 && (
            <Table size="small" style={{ tableLayout: "fixed" }}>
              <TableHeader>
                <TableRow>
                  <TableHeaderCell>压缩包</TableHeaderCell>
                  <TableHeaderCell>密码</TableHeaderCell>
                  <TableHeaderCell>文件数</TableHeaderCell>
                  <TableHeaderCell>状态</TableHeaderCell>
                </TableRow>
              </TableHeader>
              <TableBody>
                {rows.map((r, idx) => (
                  <StaggerItem key={r.archive} delay={idx * 25}>
                    <TableRow>
                      <TableCell>{r.archive.split(/[\\/]/).pop()}</TableCell>
                      <TableCell>{r.password ?? "—"}</TableCell>
                      <TableCell>{r.extracted}</TableCell>
                      <TableCell>
                        {r.error ? (
                          <span style={{ color: tokens.colorStatusDangerForeground1 }}>
                            {r.error}
                          </span>
                        ) : (
                          <span style={{ color: tokens.colorStatusSuccessForeground1 }}>成功</span>
                        )}
                      </TableCell>
                    </TableRow>
                  </StaggerItem>
                ))}
              </TableBody>
            </Table>
          )}
        </div>
      </RevealPresence>
    </div>
  );
}
