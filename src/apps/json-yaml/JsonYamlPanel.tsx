import { useState } from "react";
import {
  Button,
  Field,
  Input,
  Select,
  Text,
  Textarea,
  tokens,
} from "@fluentui/react-components";
import { ArrowSync24Regular, Checkmark24Regular, DocumentArrowDown24Regular, Save24Regular } from "@fluentui/react-icons";
import { call, errorText } from "../../lib/ipc";

type Fmt = "json" | "yaml";

export default function JsonYamlPanel() {
  const [fmt, setFmt] = useState<Fmt>("json");
  const [text, setText] = useState("");
  const [path, setPath] = useState("");
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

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
      setMsg(`Valid ${f.toUpperCase()}`);
    });

  const doConvert = () =>
    run(async () => {
      const other: Fmt = fmt === "json" ? "yaml" : "json";
      setText(await call<string>("textconf_convert", { from: fmt, to: other, content: text }));
      setFmt(other);
      setMsg(`Converted to ${other.toUpperCase()}`);
    });

  const doOpen = () =>
    run(async () => {
      const content = await call<string>("read_text_file", { path: path.trim() });
      setText(content);
      setFmt(/\.ya?ml$/i.test(path.trim()) ? "yaml" : "json");
      setMsg("File loaded");
    });

  const doSave = () =>
    run(async () => {
      await call("write_text_file", { path: path.trim(), content: text });
      setMsg("File saved");
    });

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      <div style={{ display: "flex", gap: 12, alignItems: "flex-end", flexWrap: "wrap" }}>
        <Field label="File path" style={{ flex: 1, minWidth: 220 }}>
          <Input
            value={path}
            onChange={(_, d) => setPath(d.value)}
            placeholder="/path/to/doc.json"
          />
        </Field>
        <div style={{ display: "flex", gap: 8 }}>
          <Button
            icon={<DocumentArrowDown24Regular />}
            onClick={doOpen}
            disabled={!path.trim()}
          >
            Open
          </Button>
          <Button icon={<Save24Regular />} onClick={doSave} disabled={!path.trim()}>
            Save
          </Button>
        </div>
      </div>
      <Field label="Format" style={{ maxWidth: 200 }}>
        <Select value={fmt} onChange={(_, d) => setFmt(d.value as Fmt)}>
          <option value="json">JSON</option>
          <option value="yaml">YAML</option>
        </Select>
      </Field>
      <Textarea
        rows={16}
        resize="vertical"
        spellCheck={false}
        value={text}
        onChange={(_, d) => setText(d.value)}
        placeholder={fmt === "json" ? '{\n  "hello": "orion"\n}' : "hello: orion"}
        style={{ fontFamily: tokens.fontFamilyMonospace, fontSize: 13 }}
      />
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        <Button
          appearance="primary"
          icon={<ArrowSync24Regular />}
          onClick={doFormat}
          disabled={!text.trim()}
        >
          Format
        </Button>
        <Button
          icon={<Checkmark24Regular />}
          onClick={doValidate}
          disabled={!text.trim()}
        >
          Validate
        </Button>
        <Button
          icon={<ArrowSync24Regular />}
          onClick={doConvert}
          disabled={!text.trim()}
        >
          Convert to {fmt === "json" ? "YAML" : "JSON"}
        </Button>
      </div>
      {msg && <Text style={{ color: tokens.colorStatusSuccessForeground1 }}>{msg}</Text>}
      {err && (
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          {err}
        </Text>
      )}
    </div>
  );
}
