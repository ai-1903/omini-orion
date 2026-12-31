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
import { call, errorText } from "../../lib/ipc";

interface UnzipOutcome {
  archive: string;
  output_dir: string;
  password: string | null;
  extracted: number;
  error: string | null;
}

export default function BatchUnzipPanel() {
  const [dir, setDir] = useState("");
  const [template, setTemplate] = useState("XXX{num}");
  const [start, setStart] = useState("0");
  const [end, setEnd] = useState("100");
  const [outRoot, setOutRoot] = useState("");
  const [rows, setRows] = useState<UnzipOutcome[] | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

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
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      <Field label="Folder containing .zip archives">
        <Input value={dir} onChange={(_, d) => setDir(d.value)} placeholder="/path/to/zips" />
      </Field>
      <div style={{ display: "flex", gap: 12, flexWrap: "wrap" }}>
        <Field
          label={
            <>
              Passcode pattern (<code>{"{num}"}</code> is replaced)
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
        {numberField("From", start, setStart)}
        {numberField("To", end, setEnd)}
      </div>
      <Field label="Extract to (optional, default: the same folder)">
        <Input
          value={outRoot}
          onChange={(_, d) => setOutRoot(d.value)}
          placeholder="/path/to/output"
        />
      </Field>
      <div style={{ display: "flex", gap: 8 }}>
        <Button
          appearance="primary"
          icon={<FolderZip24Regular />}
          onClick={run}
          disabled={busy || !dir.trim()}
        >
          {busy ? "Unzipping…" : "Batch unzip"}
        </Button>
      </div>
      {err && (
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          {err}
        </Text>
      )}
      {rows && rows.length === 0 && <Text>No .zip files found in that folder.</Text>}
      {rows && rows.length > 0 && (
        <Table size="small">
          <TableHeader>
            <TableRow>
              <TableHeaderCell>Archive</TableHeaderCell>
              <TableHeaderCell>Password</TableHeaderCell>
              <TableHeaderCell>Files</TableHeaderCell>
              <TableHeaderCell>Status</TableHeaderCell>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((r) => (
              <TableRow key={r.archive}>
                <TableCell>{r.archive.split(/[\\/]/).pop()}</TableCell>
                <TableCell>{r.password ?? "—"}</TableCell>
                <TableCell>{r.extracted}</TableCell>
                <TableCell>
                  {r.error ? (
                    <span style={{ color: tokens.colorStatusDangerForeground1 }}>{r.error}</span>
                  ) : (
                    "OK"
                  )}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
    </div>
  );
}
