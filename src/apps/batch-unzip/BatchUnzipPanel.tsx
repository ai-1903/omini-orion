import { useState } from "react";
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
import DropZone from "../../components/DropZone";
import { RevealPresence, StaggerItem } from "../../components/Motion";
import { call, errorText } from "../../lib/ipc";

interface UnzipOutcome {
  archive: string;
  output_dir: string;
  password: string | null;
  extracted: number;
  error: string | null;
}

export default function BatchUnzipPanel() {
  const [dirs, setDirs] = useState<string[]>([]);
  const [outDirs, setOutDirs] = useState<string[]>([]);
  const [template, setTemplate] = useState("XXX{num}");
  const [start, setStart] = useState("0");
  const [end, setEnd] = useState("100");
  const [rows, setRows] = useState<UnzipOutcome[] | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  const dir = dirs[0] ?? "";
  const outRoot = outDirs[0] ?? "";

  async function run() {
    setErr("");
    setRows(null);
    setBusy(true);
    try {
      const res = await call<UnzipOutcome[]>("batch_unzip", {
        dir: dir.trim(),
        template,
        start: Number(start),
        end: Number(end),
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
    <Field label={label} style={{ flex: 1, minWidth: 100 }}>
      <Input value={value} onChange={(_, d) => set(d.value)} inputMode="numeric" />
    </Field>
  );

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <DropZone
        label="压缩包所在文件夹"
        hint="选择包含 .zip 文件的文件夹"
        mode="folder"
        paths={dirs}
        onChange={setDirs}
        manualPlaceholder="输入压缩包所在文件夹的路径"
      />
      <div style={{ display: "flex", gap: 12, flexWrap: "wrap" }}>
        <Field
          label={
            <>
              密码模板（<code>{"{num}"}</code> 代表数字）
            </>
          }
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
      </div>
      <DropZone
        label="解压到（可选）"
        hint="留空则解压到压缩包所在文件夹"
        mode="folder"
        paths={outDirs}
        onChange={setOutDirs}
        manualPlaceholder="输入目标文件夹路径"
      />
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        <Button
          appearance="primary"
          icon={<FolderZip24Regular />}
          onClick={run}
          disabled={busy || !dir.trim()}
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
