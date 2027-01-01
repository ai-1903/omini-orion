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
import CodeEditor from "../../components/CodeEditor";
import { useEffect, useRef, useState } from "react";
import { Badge, Button, MessageBar, Subtitle1, Text } from "@fluentui/react-components";
import { SaveRegular } from "@fluentui/react-icons";
import { call, errorText } from "../../lib/ipc";
import "./compare.css";

const languages: Record<string, string> = {
  js: "JavaScript",
  jsx: "JavaScript",
  mjs: "JavaScript",
  cjs: "JavaScript",
  ts: "TypeScript",
  tsx: "TypeScript",
  json: "JSON",
  yaml: "YAML",
  yml: "YAML",
  rs: "Rust",
  py: "Python",
  html: "HTML",
  htm: "HTML",
  css: "CSS",
  md: "Markdown",
  markdown: "Markdown",
  sh: "Shell",
  bash: "Shell",
  zsh: "Shell",
  toml: "TOML",
  sql: "SQL",
  c: "C",
  h: "C",
  cpp: "C++",
  hpp: "C++",
  cc: "C++",
  go: "Go",
  java: "Java",
};
export default function OminiEditorWindow({ path }: { path: string }) {
  const [value, setValue] = useState("");
  const [saved, setSaved] = useState<string>();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [cursor, setCursor] = useState(0);
  const eol = useRef("\n");
  const name = path.split(/[\\/]/).pop() ?? path;
  const language = languages[name.split(".").pop()!.toLowerCase()] ?? "纯文本";
  const dirty = saved !== undefined && saved !== value;
  useEffect(() => {
    let active = true;
    call<{ content: string }>("read_text_file", { path })
      .then(({ content }) => {
        if (!active) return;
        eol.current = content.match(/\r\n?|\n/)?.[0] ?? "\n";
        const text = content.replace(/\r\n?/g, "\n");
        setSaved(text);
        setValue(text);
      })
      .catch((e) => {
        if (active) setError("无法读取文件，请选择不超过 5 MiB 的 UTF-8 文本。" + errorText(e));
      });
    return () => {
      active = false;
    };
  }, [path]);
  async function save() {
    if (!dirty || saving) return;
    setSaving(true);
    setError("");
    try {
      await call("write_text_file", { path, content: value.replaceAll("\n", eol.current) });
      setSaved(value);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setSaving(false);
    }
  }
  useEffect(() => {
    function shortcut(e: KeyboardEvent) {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        void save();
      }
    }
    window.addEventListener("keydown", shortcut);
    return () => window.removeEventListener("keydown", shortcut);
  });
  const before = value.slice(0, cursor);
  return (
    <>
      <header className="orion-child-header">
        <Subtitle1>Omini Editor</Subtitle1>
        <Text title={path} truncate wrap={false} style={{ flex: 1, minWidth: 0 }}>
          {dirty ? "● " : ""}
          {name}
        </Text>
        <Badge appearance="tint">{language}</Badge>
        <Text>
          行 {before.split("\n").length}, 列 {before.length - before.lastIndexOf("\n")}
        </Text>
        <Button
          appearance="primary"
          style={{ borderColor: "white" }}
          disabled={!dirty || saving}
          icon={<SaveRegular />}
          onClick={save}
        >
          {saving ? "保存中" : "保存"}
        </Button>
      </header>
      {error && (
        <MessageBar intent="error" style={{ position: "absolute", top: 48, zIndex: 3 }}>
          {error}
        </MessageBar>
      )}
      <div style={{ height: "calc(100vh - 48px)" }}>
        <CodeEditor label="文件内容" language={language} disabled={saved === undefined}
          value={value} onChange={setValue} onCursor={setCursor} />
      </div>
    </>
  );
}
