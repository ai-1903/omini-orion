import { useState } from "react";
import {
  Button,
  Field,
  Select,
  Text,
  Textarea,
  tokens,
} from "@fluentui/react-components";
import {
  ArrowSync24Regular,
  Checkmark24Regular,
  DocumentArrowDown24Regular,
  Save24Regular,
} from "@fluentui/react-icons";
import DropZone from "../../components/DropZone";
import { RevealPresence } from "../../components/Motion";
import { call, errorText } from "../../lib/ipc";

type Fmt = "json" | "yaml";

export default function JsonYamlPanel() {
  const [fmt, setFmt] = useState<Fmt>("json");
  const [text, setText] = useState("");
  const [paths, setPaths] = useState<string[]>([]);
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  const path = paths[0] ?? "";

  function reset() {
    setErr("");
    setMsg("");
  }

  async function run(fn: () => Promise<void>) {
    reset();
    try {
      await fn();
    } catch (e) {
      setErr(errorText(e));
    }
  }

  const doFormat = () =>
    run(async () => setText(await call<string>("textconf_format", { format: fmt, content: text })));

  const doValidate = () =>
    run(async () => {
      const f = await call<string>("textconf_validate", { format: fmt, content: text });
      setMsg(`${f.toUpperCase()} 校验通过`);
    });

  const doConvert = () =>
    run(async () => {
      const other: Fmt = fmt === "json" ? "yaml" : "json";
      setText(await call<string>("textconf_convert", { from: fmt, to: other, content: text }));
      setFmt(other);
      setMsg(`已转换为 ${other.toUpperCase()}`);
    });

  const doOpen = () =>
    run(async () => {
      const content = await call<string>("read_text_file", { path: path.trim() });
      setText(content);
      setFmt(/\.ya?ml$/i.test(path.trim()) ? "yaml" : "json");
      setMsg("文件已加载");
    });

  const doSave = () =>
    run(async () => {
      await call("write_text_file", { path: path.trim(), content: text });
      setMsg("文件已保存");
    });

  async function handleBrowserFiles(files: File[]) {
    const file = files[0];
    if (!file) return;
    reset();
    try {
      const content = await file.text();
      setText(content);
      setFmt(/\.ya?ml$/i.test(file.name) ? "yaml" : "json");
      setMsg(`已加载 ${file.name}`);
    } catch (e) {
      setErr(errorText(e));
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <DropZone
        label="JSON / YAML 文件"
        hint="支持 .json、.yaml 和 .yml 文件"
        mode="file"
        accept=".json,.yaml,.yml"
        paths={paths}
        onChange={setPaths}
        onBrowserFiles={handleBrowserFiles}
        manualPlaceholder="输入配置文件路径"
      />

      <div style={{ display: "flex", gap: 12, alignItems: "flex-end", flexWrap: "wrap" }}>
        <Field label="文件格式" style={{ minWidth: 160 }}>
          <Select value={fmt} onChange={(_, d) => setFmt(d.value as Fmt)}>
            <option value="json">JSON</option>
            <option value="yaml">YAML</option>
          </Select>
        </Field>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <Button
            icon={<DocumentArrowDown24Regular />}
            onClick={doOpen}
            disabled={!path.trim()}
          >
            从路径打开
          </Button>
          <Button icon={<Save24Regular />} onClick={doSave} disabled={!path.trim()}>
            保存到指定路径
          </Button>
        </div>
      </div>

      <Textarea
        rows={16}
        resize="vertical"
        spellCheck={false}
        value={text}
        onChange={(_, d) => setText(d.value)}
        placeholder={fmt === "json" ? '{\n  "名称": "ORION"\n}' : "名称: ORION"}
        style={{ fontFamily: tokens.fontFamilyMonospace, fontSize: 13 }}
      />

      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        <Button
          appearance="primary"
          icon={<ArrowSync24Regular />}
          onClick={doFormat}
          disabled={!text.trim()}
        >
          格式化
        </Button>
        <Button
          icon={<Checkmark24Regular />}
          onClick={doValidate}
          disabled={!text.trim()}
        >
          校验
        </Button>
        <Button
          icon={<ArrowSync24Regular />}
          onClick={doConvert}
          disabled={!text.trim()}
        >
          转换为 {fmt === "json" ? "YAML" : "JSON"}
        </Button>
      </div>

      <RevealPresence visible={Boolean(msg)} unmountOnExit>
        <Text style={{ color: tokens.colorStatusSuccessForeground1 }}>{msg}</Text>
      </RevealPresence>
      <RevealPresence visible={Boolean(err)} unmountOnExit>
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          {err}
        </Text>
      </RevealPresence>
    </div>
  );
}
