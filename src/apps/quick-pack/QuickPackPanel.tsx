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
import { useState } from "react";
import { Button, Field, ProgressBar, Radio, RadioGroup, Slider, Text, tokens } from "@fluentui/react-components";
import { Archive24Regular } from "@fluentui/react-icons";
import { listen } from "@tauri-apps/api/event";
import PathPickerField from "../../components/PathPickerField";
import DropZone from "../../components/DropZone";
import { RevealPresence } from "../../components/Motion";
import { call, errorText, isTauri } from "../../lib/ipc";

export default function QuickPackPanel() {
  const [paths, setPaths] = useState<string[]>([]);
  const [mode, setMode] = useState<"tar" | "tar.gz">("tar.gz");
  const [compressionLevel, setCompressionLevel] = useState(6);
  const [percent, setPercent] = useState(0);
  const [output, setOutput] = useState("");
  const [result, setResult] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  async function pack() {
    setErr("");
    setResult("");
    setBusy(true);
    setPercent(0);
    let stop: (() => void) | undefined;
    try {
      if (isTauri()) {
        stop = await listen<{ percent: number }>("pack-progress", ({ payload }) => {
          setPercent(Math.round(payload.percent));
        });
      }
      const out = await call<string>("pack_paths", {
        paths, output: output.trim(), mode, compressionLevel,
      });
      setPercent(100);
      setResult(out);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      stop?.();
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
      <Field label="归档格式">
        <RadioGroup layout="horizontal" disabled={busy} value={mode}
          onChange={(_, { value }) => {
            if (value !== "tar" && value !== "tar.gz") return;
            setMode(value);
            setOutput(path => path.replace(/\.tar(?:\.gz)?$/i, `.${value}`));
          }}>
          <Radio value="tar" label="仅打包（.tar，不压缩）" />
          <Radio value="tar.gz" label="打包并压缩（.tar.gz）" />
        </RadioGroup>
      </Field>
      <RevealPresence visible={mode === "tar.gz"} unmountOnExit>
        <div>
          <Field label={`压缩强度：${compressionLevel}`}>
            <Slider min={1} max={9} step={1} disabled={busy} value={compressionLevel}
              onChange={(_, data) => setCompressionLevel(data.value)} />
          </Field>
          <div style={{ display: "flex", justifyContent: "space-between" }}>
            {([[1, "快速"], [6, "标准"], [9, "极限"]] as const).map(([level, label]) => (
              <Button key={level} appearance="subtle" size="small" disabled={busy}
                onClick={() => setCompressionLevel(level)}>{level} {label}</Button>
            ))}
          </div>
        </div>
      </RevealPresence>
      <PathPickerField label="输出归档" mode="save" disabled={busy}
        value={output} onChange={setOutput} defaultSaveName={`archive.${mode}`}
        placeholder={`例如 /Users/Shared/备份.${mode}`} />
      <RevealPresence visible={busy} unmountOnExit>
        <div style={{ display: "grid", gridTemplateColumns: "1fr auto", alignItems: "center", gap: 12 }}>
          <ProgressBar aria-label="打包进度" value={percent / 100} />
          <Text>{percent}%</Text>
        </div>
      </RevealPresence>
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
