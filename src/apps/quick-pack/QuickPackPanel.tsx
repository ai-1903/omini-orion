import { useState } from "react";
import { Button, Field, Input, Text, tokens } from "@fluentui/react-components";
import { Archive24Regular } from "@fluentui/react-icons";
import DropZone from "../../components/DropZone";
import { RevealPresence } from "../../components/Motion";
import { call, errorText } from "../../lib/ipc";

export default function QuickPackPanel() {
  const [paths, setPaths] = useState<string[]>([]);
  const [output, setOutput] = useState("");
  const [result, setResult] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  async function pack() {
    setErr("");
    setResult("");
    setBusy(true);
    try {
      const out = await call<string>("pack_paths", { paths, output: output.trim() });
      setResult(out);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <DropZone
        label="待打包的文件或文件夹"
        hint="可拖入多个文件或文件夹，也可点击选择文件"
        mode="any"
        multiple
        paths={paths}
        onChange={setPaths}
        manualPlaceholder="输入文件或文件夹路径"
      />
      <Field label="输出路径（.tar.gz）">
        <Input
          value={output}
          onChange={(_, d) => setOutput(d.value)}
          placeholder="例如 /Users/Shared/备份.tar.gz"
        />
      </Field>
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        <Button
          appearance="primary"
          icon={<Archive24Regular />}
          onClick={pack}
          disabled={busy || paths.length === 0 || !output.trim()}
        >
          {busy ? "正在打包…" : "开始打包"}
        </Button>
      </div>

      <RevealPresence visible={Boolean(err)} unmountOnExit>
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          {err}
        </Text>
      </RevealPresence>

      <RevealPresence visible={Boolean(result)} unmountOnExit>
        <Text style={{ color: tokens.colorStatusSuccessForeground1 }}>
          已创建 <code>{result}</code>
        </Text>
      </RevealPresence>
    </div>
  );
}
