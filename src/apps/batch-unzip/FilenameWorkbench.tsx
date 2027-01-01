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
import DeleteButton from "../../components/DeleteButton";
import { useRef, useState } from "react";
import { Button, Card, Field, Dropdown, Option, Subtitle1, Text, ToggleButton, tokens } from "@fluentui/react-components";
import { StaggerItem } from "../../components/Motion";

export interface FilenameToken {
  index: number;
  kind: "letters" | "digits" | "separator" | "other";
  text: string;
}

export interface FilenameSliceRule {
  tokenIndex: number;
  tokenKind: string;
  charIndex: number | null;
}

export interface ScannedArchive {
  fileName: string;
  stem: string;
  tokens: FilenameToken[];
}

export interface UnzipScanResult {
  archives: ScannedArchive[];
  patternSummary: string;
}

const names: Record<string, string> = {
  letters: "字母", digits: "数字", separator: "分隔符", other: "其他字符",
};

export const exampleScan: UnzipScanResult = {
  patternSummary: "字母 + 分隔符 + 数字",
  archives: ["134584", "21735", "9601234"].map(number => ({
    stem: `AS_${number}`,
    fileName: `AS_${number}.zip`,
    tokens: [
      { index: 0, kind: "letters", text: "AS" },
      { index: 1, kind: "separator", text: "_" },
      { index: 2, kind: "digits", text: number },
    ],
  })),
};

function describe({ tokenIndex, tokenKind, charIndex }: FilenameSliceRule) {
  const group = `第${tokenIndex + 1}组${names[tokenKind]}`;
  if (charIndex === null) return group;
  return group + (charIndex < 0 ? `[倒数第${-charIndex}位]` : `[第${charIndex + 1}位]`);
}

function extract(archive: ScannedArchive, rules: FilenameSliceRule[]) {
  if (!rules.length) return archive.stem;
  let value = "";
  for (const { tokenIndex, charIndex } of rules) {
    const token = archive.tokens.find(t => t.index === tokenIndex);
    if (!token) continue;
    const part = charIndex === null ? token.text : Array.from(token.text).at(charIndex);
    value += part ?? "";
  }
  return value;
}

interface Props {
  scan: UnzipScanResult;
  rules: FilenameSliceRule[];
  onChange: (rules: FilenameSliceRule[]) => void;
  template: string;
  start: string;
  onInsert: () => void;
}

export default function FilenameWorkbench({ scan, rules, onChange, template, start, onInsert }: Props) {
  const [sample, setSample] = useState(0);
  const [expanded, setExpanded] = useState<number[]>([]);
  const beforeClick = useRef<FilenameSliceRule[]>([]);
  const archive = scan.archives[sample];
  if (!archive) return <Text>此文件夹中没有 .zip 文件。</Text>;
  const pattern = archive.tokens.map(t => names[t.kind]).join(" + ");
  const mixed = scan.patternSummary.startsWith("Mixed filename patterns");
  const previews = scan.archives.slice(0, 3);

  function pill(token: FilenameToken, text: string, charIndex: number | null, delay: number) {
    const rule = { tokenIndex: token.index, tokenKind: token.kind, charIndex };
    const index = rules.findIndex(r => r.tokenIndex === token.index
      && r.charIndex === charIndex);
    const canSplit = charIndex === null && Array.from(text).length > 1;
    return (
      <StaggerItem key={`${token.index}-${charIndex}`} delay={Math.min(delay * 32, 240)}>
        <ToggleButton checked={index >= 0} title={describe(rule)}
          aria-label={`${describe(rule)}：${text}`}
          style={{ minWidth: 34, borderRadius: tokens.borderRadiusCircular, whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}
          onClick={event => {
            // Restore the selection from before the first click of a double-click.
            if (canSplit && event.detail === 2) {
              onChange(beforeClick.current);
              setExpanded(items => [...items, token.index]);
              return;
            }
            beforeClick.current = rules;
            onChange(index < 0 ? [...rules, rule] : rules.filter((_, i) => i !== index));
          }}>
          {text.trim() ? text : "空格"}
        </ToggleButton>
      </StaggerItem>
    );
  }

  return (
    <Card appearance="outline" style={{ overflowWrap: "anywhere" }}>
      <Subtitle1>智能扫描</Subtitle1>
      <Text>共找到 {scan.archives.length} 个压缩包{mixed ? "，命名格式不一，当前示例为" : "，命名格式为"} {pattern}</Text>
      {scan.archives.length > 1 && (
        <Field label="示例文件">
          <Dropdown style={{ minWidth: 0 }} selectedOptions={[String(sample)]} value={archive.fileName} onOptionSelect={(_, data) => {
            setSample(Number(data.optionValue));
            setExpanded([]);
          }}>
            {scan.archives.map((a, i) => <Option key={a.fileName} value={String(i)}>{a.fileName}</Option>)}
          </Dropdown>
        </Field>
      )}
      <Text>双击拆分字符，单击按顺序选取，再次单击取消选择。</Text>
      <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
        {archive.tokens.map(token => {
          if (!expanded.includes(token.index)) return pill(token, token.text, null, 0);
          const chars = Array.from(token.text);
          return chars.map((char, i) => pill(token, char,
            chars.length >= 3 && i >= chars.length / 2 ? i - chars.length : i, i));
        })}
      </div>
      <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
        <Button size="small" disabled={!expanded.length} onClick={() => setExpanded([])}>收起拆分</Button>
        <DeleteButton size="small" disabled={!rules.length} message="确定清空已选规则吗？" onConfirm={() => onChange([])}>清空选择</DeleteButton>
        <Button size="small" onClick={onInsert}>{"插入 {filename}"}</Button>
      </div>
      <Text weight="semibold">{"已选 {filename} 规则："}{rules.length ? rules.map(describe).join(" + ") : "完整文件名（不含扩展名）"}</Text>
      <Text size={200}>{template.includes("{num}") ? "密码预览（按起始数字计算）" : "密码预览"}</Text>
      {previews.map(item => {
        const value = extract(item, rules);
        const password = template.replaceAll("{filename}", () => value).replaceAll("{num}", String(Number(start) || 0));
        return <Text key={item.fileName}>
          {item.fileName} → {"{filename}"} = {value || "（空）"} → 密码：{password || "（空）"}
        </Text>;
      })}
      {scan.archives.length > 3 && (
        <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
          仅预览前 3 项，共 {scan.archives.length} 个压缩包
        </Text>
      )}
    </Card>
  );
}
