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
import { useEffect, useRef, useState } from "react";
import {
  Badge,
  Button,
  Caption1,
  Card,
  Dropdown,
  Field,
  Input,
  MessageBar,
  Option,
  Switch,
  Table,
  TableBody,
  TableCell,
  TableHeader,
  TableHeaderCell,
  TableRow,
  Text,
  makeStyles,
  tokens,
} from "@fluentui/react-components";
import { ArrowUndoRegular, RenameRegular } from "@fluentui/react-icons";
import DropZone from "../../components/DropZone";
import { call, errorText } from "../../lib/ipc";
import { createViewCache } from "../../lib/viewCache";

const scopes = { name: "仅文件名", extension: "仅扩展名", both: "文件名与扩展名" };
const cases = {
  none: "不修改",
  lower: "全小写",
  upper: "全大写",
  capitalize: "首字母大写",
  title: "每个单词首字母大写",
};
const toggles = {
  useRegex: "使用正则表达式",
  caseSensitive: "区分大小写",
  matchAll: "匹配全部出现",
  enumerateItems: "启用序号枚举 (${})",
};
const reasons: Record<string, string> = {
  "Invalid filename": "文件名无效",
  "Duplicate target": "目标名称重复",
  "Destination exists": "目标文件已存在",
};
const initial = {
  search: "",
  replace: "",
  applyTo: "name",
  textCase: "none",
  useRegex: false,
  caseSensitive: false,
  matchAll: true,
  enumerateItems: false,
};
type Pair = { sourcePath: string; targetPath: string };
type Entry = {
  sourcePath: string;
  targetPath: string;
  oldName: string;
  newName: string;
  changed: boolean;
  conflict: string | null;
};
const useRename = createViewCache({
  paths: [] as string[],
  rules: initial,
  undoPairs: [] as Pair[],
  busy: false,
  error: "",
  notice: "",
});
const useStyles = makeStyles({
  grid: {
    display: "grid",
    gridTemplateColumns: "repeat(2,minmax(0,1fr))",
    gap: "12px 20px",
    alignItems: "start",
    "@media (max-width: 580px)": { gridTemplateColumns: "minmax(0,1fr)" },
  },
  row: { display: "flex", alignItems: "center", flexWrap: "wrap", gap: "8px" },
  options: { minWidth: 0, width: "100%" },
  header: { position: "sticky", top: 0, zIndex: 1, backgroundColor: tokens.colorNeutralBackground2 },
});
export default function BatchRenamePanel() {
  const styles = useStyles();
  const [{ paths, rules, undoPairs, busy, error, notice }, update] = useRename();
  const [preview, setPreview] = useState<{
    paths: string[];
    rules: typeof initial;
    entries: Entry[];
    error?: string;
  }>();
  const replacement = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!paths.length || busy) return;
    let active = true;
    const timer = setTimeout(async () => {
      try {
        const entries = await call<Entry[]>("batch_rename_preview", { paths, options: rules });
        if (active) setPreview({ paths, rules, entries });
      } catch (e) {
        if (active) setPreview({ paths, rules, entries: [], error: errorText(e) });
      }
    }, 250);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [paths, rules, busy]);
  // Never apply a preview from an earlier set of inputs, even during debounce.
  const current = preview?.paths === paths && preview.rules === rules ? preview : undefined;
  const entries = current?.entries ?? [];
  const conflicts = entries.filter((e) => e.conflict).length;
  const pairs = entries
    .filter((e) => e.changed)
    .map((e) => ({ sourcePath: e.sourcePath, targetPath: e.targetPath }));
  function change(patch: Partial<typeof initial>) {
    update({ rules: { ...rules, ...patch }, error: "", notice: "" });
  }
  function insert(token: string) {
    const input = replacement.current;
    const start = input?.selectionStart ?? rules.replace.length;
    const end = input?.selectionEnd ?? start;
    change({
      replace: rules.replace.slice(0, start) + token + rules.replace.slice(end),
      enumerateItems: rules.enumerateItems || token.startsWith("${"),
    });
    requestAnimationFrame(() => {
      input?.focus();
      input?.setSelectionRange(start + token.length, start + token.length);
    });
  }
  async function apply(undo: boolean) {
    const operations = undo ? undoPairs : pairs;
    update({ busy: true, error: "", notice: "" });
    setPreview(undefined);
    try {
      const result = await call<{ renamedCount: number; undoPairs: Pair[] }>("batch_rename_apply", {
        pairs: operations,
      });
      const moved = new Map(operations.map((p) => [p.sourcePath, p.targetPath]));
      update({
        paths: paths.map((p) => moved.get(p) ?? p),
        undoPairs: undo ? [] : result.undoPairs,
        notice: `已${undo ? "撤销" : "完成"} ${result.renamedCount} 个文件的重命名。`,
      });
    } catch (e) {
      update({ error: errorText(e) });
    } finally {
      update({ busy: false });
    }
  }
  function dropdown(key: "applyTo" | "textCase", label: string, options: Record<string, string>) {
    return (
      <Field label={label}>
        <Dropdown
          className={styles.options}
          disabled={busy}
          value={options[rules[key]]}
          selectedOptions={[rules[key]]}
          onOptionSelect={(_, d) => {
            if (d.optionValue) change({ [key]: d.optionValue });
          }}
        >
          {Object.entries(options).map(([value, text]) => (
            <Option key={value} value={value}>
              {text}
            </Option>
          ))}
        </Dropdown>
      </Field>
    );
  }
  return (
    <>
      <div style={{ maxHeight: 260, overflowY: "auto" }}>
        {!busy && (
          <DropZone
            label="待重命名文件"
            multiple
            mode="file"
            paths={paths}
            onChange={(paths) => {
              if (!busy) update({ paths, error: "", notice: "" });
            }}
          />
        )}
      </div>
      <Card appearance="outline">
        <Text weight="semibold">重命名规则</Text>
        <div className={styles.grid}>
          <Field label="查找内容" hint="留空时，替换内容将覆盖整个应用范围。">
            <Input disabled={busy} value={rules.search} onChange={(_, d) => change({ search: d.value })} />
          </Field>
          <div style={{ display: "grid", gap: 8 }}>
            <Field label="替换为">
              <Input
                ref={replacement}
                disabled={busy}
                value={rules.replace}
                onChange={(_, d) => change({ replace: d.value })}
              />
            </Field>
            <div className={styles.row}>
              {["${}", "${start=1,padding=3}", "$YYYY", "$MM", "$DD"].map((token) => (
                <Button
                  key={token}
                  size="small"
                  shape="circular"
                  disabled={busy}
                  onClick={() => insert(token)}
                >
                  {token}
                </Button>
              ))}
            </div>
            <Caption1>日期变量取自文件修改日期。</Caption1>
          </div>
          {dropdown("applyTo", "应用范围", scopes)}
          {dropdown("textCase", "大小写转换", cases)}
          {(Object.keys(toggles) as (keyof typeof toggles)[]).map((key) => (
            <Switch
              key={key}
              disabled={busy}
              checked={rules[key]}
              label={toggles[key]}
              onChange={(_, d) => change({ [key]: d.checked })}
            />
          ))}
        </div>
      </Card>
      <div className={styles.row}>
        <Text weight="semibold">实时预览</Text>
        <Badge appearance="tint">{pairs.length} 项更改</Badge>
        {!!conflicts && <Badge color="danger">{conflicts} 项冲突</Badge>}
        <Button
          style={{ marginLeft: "auto" }}
          appearance="primary"
          icon={<RenameRegular />}
          disabled={busy || !pairs.length || !!conflicts}
          onClick={() => apply(false)}
        >
          执行重命名
        </Button>
        {!!undoPairs.length && (
          <Button icon={<ArrowUndoRegular />} disabled={busy} onClick={() => apply(true)}>
            撤销上次重命名
          </Button>
        )}
      </div>
      {notice && <MessageBar intent="success">{notice}</MessageBar>}
      {(error || current?.error) && <MessageBar intent="error">{error || current?.error}</MessageBar>}
      <div style={{ maxHeight: "45vh", overflowY: "auto" }}>
        <Table aria-label="重命名预览">
          <TableHeader className={styles.header}>
            <TableRow>
              <TableHeaderCell>原文件名</TableHeaderCell>
              <TableHeaderCell>新文件名</TableHeaderCell>
              <TableHeaderCell>状态</TableHeaderCell>
            </TableRow>
          </TableHeader>
          <TableBody>
            {entries.map((e) => (
              <TableRow key={e.sourcePath}>
                <TableCell title={e.sourcePath}>{e.oldName}</TableCell>
                <TableCell title={e.targetPath}>{e.newName}</TableCell>
                <TableCell>
                  <Badge appearance="tint" color={e.conflict ? "danger" : e.changed ? "success" : "subtle"}>
                    {e.conflict ? "冲突" : e.changed ? "待重命名" : "无变化"}
                  </Badge>{" "}
                  {e.conflict && (reasons[e.conflict] ?? e.conflict)}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
      {!current && (
        <Caption1 align="center">
          {busy ? "正在处理…" : paths.length ? "正在生成预览…" : "添加文件后即可预览重命名结果。"}
        </Caption1>
      )}
    </>
  );
}
