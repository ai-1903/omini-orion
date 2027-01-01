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
import { Button, Tab, TabList, Text, tokens } from "@fluentui/react-components";
import {
  AddRegular,
  CheckmarkRegular,
  CopyRegular,
  DocumentArrowDownRegular,
  SaveRegular,
} from "@fluentui/react-icons";
import DropZone from "../../components/DropZone";
import { call, errorText, isTauri } from "../../lib/ipc";
import TreeEditor from "./TreeEditor";
import { append, container, createNode, parseTree, serialize, type TreeNode } from "./tree";

type Format = "json" | "yaml";
type Mode = Format | "visual";
const modes = { visual: "可视化编辑", json: "JSON 源码", yaml: "YAML 源码" };
const row = { display: "flex", gap: 8, flexWrap: "wrap" } as const;
const fileFormat = (name: string): Format => (/\.ya?ml$/i.test(name) ? "yaml" : "json");
const convert = (content: string, from: Format, to: Format) =>
  call<string>("textconf_convert", { content, from, to });

export default function JsonYamlPanel() {
  const [mode, setMode] = useState<Mode>("visual");
  const [root, setRoot] = useState(() => createNode("object"));
  const [collapsed, setCollapsed] = useState(new Set<number>());
  const [json, setJson] = useState("{}");
  const [yaml, setYaml] = useState<string>();
  const [paths, setPaths] = useState<string[]>([]);
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");
  const [invalid, setInvalid] = useState("");
  const [busy, setBusy] = useState(false);
  const revision = useRef(0);
  const path = paths[0]?.trim() ?? "";
  const visual = mode === "visual";
  const format = mode === "yaml" ? "yaml" : "json";
  const content = format === "yaml" ? (yaml ?? "") : json;
  const blocked = busy || !!invalid;

  // Cache the other source after typing pauses. Never replace hand-written YAML.
  useEffect(() => {
    if (!isTauri() || yaml !== undefined || blocked || mode === "yaml") return;
    let active = true;
    const timer = window.setTimeout(() => {
      void convert(json, "json", "yaml")
        .then((text) => {
          if (active) setYaml(text);
        })
        .catch(() => {
          // Explicit YAML actions retry and report conversion errors.
        });
    }, 250);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [json, yaml, blocked, mode]);

  function reset() {
    setErr("");
    setMsg("");
    return ++revision.current;
  }

  // Keep incomplete source intact and ignore conversions superseded by later edits.
  async function source(text: string, fmt: Format) {
    const version = reset();
    setMode(fmt);
    setYaml(fmt === "yaml" ? text : undefined);
    if (fmt === "json") setJson(text);
    setInvalid("");
    setBusy(fmt === "yaml");
    try {
      const raw = fmt === "json" ? text : await convert(text, "yaml", "json");
      if (version !== revision.current) return;
      const tree = parseTree(raw);
      setJson(raw);
      setRoot(tree);
      setCollapsed(new Set());
    } catch (error) {
      if (version === revision.current) setInvalid("无法同步到可视化编辑器。" + errorText(error));
    } finally {
      if (version === revision.current) setBusy(false);
    }
  }

  function edit(tree: TreeNode) {
    reset();
    setBusy(false);
    setRoot(tree);
    setYaml(undefined);
    try {
      setJson(serialize(tree));
      setInvalid("");
    } catch (error) {
      setInvalid(errorText(error));
    }
  }

  async function run(action: (current: () => boolean) => Promise<void>) {
    const version = reset();
    const current = () => version === revision.current;
    setBusy(true);
    try {
      await action(current);
    } catch (error) {
      if (current()) setErr(errorText(error));
    } finally {
      if (current()) setBusy(false);
    }
  }

  async function output(fmt: Format) {
    if (fmt === "json") return json;
    return yaml ?? convert(json, "json", "yaml");
  }

  function switchMode(next: Mode) {
    if (next === mode || blocked) return;
    if (next !== "yaml" || yaml !== undefined) {
      reset();
      setMode(next);
      return;
    }
    void run(async (current) => {
      const text = await output("yaml");
      if (current()) {
        setYaml(text);
        setMode(next);
      }
    });
  }

  function copy(fmt: Format) {
    void run(async (current) => {
      const text = await output(fmt);
      if (!current()) return;
      await navigator.clipboard.writeText(text);
      if (current()) setMsg("已复制 " + fmt.toUpperCase());
    });
  }

  function open(name: string, read: () => Promise<string>) {
    return run(async (current) => {
      const text = await read();
      if (current()) await source(text, fileFormat(name));
    });
  }

  function collapseAll() {
    const ids = new Set<number>();
    function visit(node: TreeNode) {
      if (container(node)) ids.add(node.id);
      node.children.forEach(visit);
    }
    visit(root);
    setCollapsed(ids);
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
      <DropZone
        label="JSON / YAML 文件"
        hint="支持 .json、.yaml 和 .yml 文件"
        mode="file"
        accept=".json,.yaml,.yml"
        paths={paths}
        onChange={setPaths}
        onBrowserFiles={async (files) => {
          const file = files[0];
          if (file) await open(file.name, () => file.text());
        }}
        manualPlaceholder="输入配置文件路径"
      />
      <div style={row}>
        <Button
          icon={<DocumentArrowDownRegular />}
          disabled={!path || busy}
          onClick={() => open(path, () => call<string>("read_text_file", { path }))}
        >
          从路径打开
        </Button>
        <Button
          icon={<SaveRegular />}
          disabled={!path || busy || (visual && !!invalid)}
          onClick={() =>
            run(async (current) => {
              const text = visual ? await output(fileFormat(path)) : content;
              if (!current()) return;
              await call("write_text_file", { path, content: text });
              if (current()) setMsg("文件已保存");
            })
          }
        >
          保存到指定路径
        </Button>
      </div>
      <TabList selectedValue={mode} onTabSelect={(_, d) => switchMode(d.value as Mode)}>
        {Object.entries(modes).map(([value, label]) => (
          <Tab key={value} value={value} disabled={blocked && mode !== value}>
            {label}
          </Tab>
        ))}
      </TabList>
      <div style={row}>
        {visual && (
          <>
            <Button
              appearance="primary"
              icon={<AddRegular />}
              disabled={!container(root)}
              onClick={() => {
                setCollapsed(new Set([...collapsed].filter((id) => id !== root.id)));
                edit(append(root));
              }}
            >
              添加根节点
            </Button>
            <Button onClick={() => setCollapsed(new Set())}>展开全部</Button>
            <Button onClick={collapseAll}>折叠全部</Button>
          </>
        )}
        <Button
          disabled={busy || (visual && !!invalid)}
          onClick={() =>
            run(async (current) => {
              if (format === "json") {
                const pretty = serialize(parseTree(json));
                setJson(pretty);
                setMsg("JSON 已格式化");
              } else {
                const pretty = await call<string>("textconf_format", { format, content });
                if (current()) await source(pretty, format);
              }
            })
          }
        >
          格式化
        </Button>
        <Button icon={<CopyRegular />} disabled={blocked} onClick={() => copy("json")}>
          复制 JSON
        </Button>
        <Button icon={<CopyRegular />} disabled={blocked} onClick={() => copy("yaml")}>
          复制 YAML
        </Button>
        <Button
          icon={<CheckmarkRegular />}
          disabled={busy || (visual && !!invalid)}
          onClick={() =>
            run(async (current) => {
              if (isTauri() || format === "yaml") await call("textconf_validate", { format, content });
              if (format === "json") parseTree(content);
              if (current()) setMsg(format.toUpperCase() + " 校验通过");
            })
          }
        >
          校验
        </Button>
      </div>
      {msg && (
        <Text role="status" style={{ color: tokens.colorStatusSuccessForeground1 }}>
          {msg}
        </Text>
      )}
      {(invalid || err) && (
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          {invalid || err}
        </Text>
      )}
      {visual ? (
        <TreeEditor
          node={root}
          change={edit}
          collapsed={collapsed}
          toggle={(id) => {
            const next = new Set(collapsed);
            if (next.has(id)) next.delete(id);
            else next.add(id);
            setCollapsed(next);
          }}
        />
      ) : (
        <div style={{ height: 420, minHeight: 160, resize: "vertical", overflow: "hidden" }}>
          <CodeEditor key={format} label={modes[mode]} language={format.toUpperCase()}
            value={content} onChange={text => void source(text, format)} />
        </div>
      )}
    </div>
  );
}
