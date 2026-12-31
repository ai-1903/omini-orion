import { useState } from "react";
import { Button, Field, Input, Text, Textarea, tokens } from "@fluentui/react-components";
import { Archive24Regular } from "@fluentui/react-icons";
import { call, errorText } from "../../lib/ipc";

export default function QuickPackPanel() {
  const [paths, setPaths] = useState("");
  const [output, setOutput] = useState("");
  const [result, setResult] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  async function pack() {
    setErr("");
    setResult("");
    setBusy(true);
    try {
      const list = paths
        .split("\n")
        .map((s) => s.trim())
        .filter(Boolean);
      const out = await call<string>("pack_paths", { paths: list, output: output.trim() });
      setResult(out);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      <Field label="Files or folders to pack (one path per line)">
        <Textarea
          rows={4}
          value={paths}
          onChange={(_, d) => setPaths(d.value)}
          placeholder={"/path/to/file\n/path/to/folder"}
        />
      </Field>
      <Field label="Output archive (.tar.gz)">
        <Input
          value={output}
          onChange={(_, d) => setOutput(d.value)}
          placeholder="/path/to/out.tar.gz"
        />
      </Field>
      <div style={{ display: "flex", gap: 8 }}>
        <Button
          appearance="primary"
          icon={<Archive24Regular />}
          onClick={pack}
          disabled={busy || !paths.trim() || !output.trim()}
        >
          {busy ? "Packing…" : "Pack"}
        </Button>
      </div>
      {err && (
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          {err}
        </Text>
      )}
      {result && (
        <Text style={{ color: tokens.colorStatusSuccessForeground1 }}>
          Created <code>{result}</code>
        </Text>
      )}
    </div>
  );
}
