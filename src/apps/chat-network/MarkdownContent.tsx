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
import { memo, useState, type ReactNode } from "react";
import { Badge, Button, Link } from "@fluentui/react-components";
import { Copy16Regular } from "@fluentui/react-icons";

function CodeBlock({ language, code }: { language: string; code: string }) {
  const [label, setLabel] = useState("复制");
  async function copy() {
    try {
      await navigator.clipboard.writeText(code);
      setLabel("已复制");
    } catch {
      setLabel("复制失败，请手动复制");
    }
  }
  return (
    <div className="oc-code">
      <div className="oc-between">
        <Badge appearance="tint">{language || "纯文本"}</Badge>
        <Button
          size="small"
          appearance="subtle"
          icon={<Copy16Regular />}
          onClick={copy}
          onBlur={() => setLabel("复制")}
        >
          {label}
        </Button>
      </div>
      <pre style={{ background: "var(--code-bg)", color: "var(--code-text)" }}>
        <code style={{ fontFamily: "var(--code-font)", fontWeight: 500, color: "inherit" }}>{code}</code>
      </pre>
    </div>
  );
}

// Only emit React text and known elements. Never interpret embedded HTML.
function inline(text: string, depth = 0, links = true): ReactNode {
  if (depth >= 8) return text;
  const nodes: ReactNode[] = [];
  const tokens =
    /\\([\\*`~[\]|])|`([^`\n]+)`|\[([^\]\n]+)\]\(([^\s()]+(?:\([^()\s]*\)[^\s()]*)*)\)|\*\*\*([^*]+)\*\*\*|\*\*(?!\s)(.+?)(?<!\s)\*\*(?!\*)|~~(.+?)~~|\*(?![\s*])([^*]+?)(?<!\s)\*/g;
  let end = 0;
  for (const match of text.matchAll(tokens)) {
    const [raw, escaped, code, label, href, both, bold, strike, italic] = match;
    const key = match.index;
    nodes.push(text.slice(end, key));
    end = key + raw.length;
    if (escaped) nodes.push(escaped);
    else if (code) nodes.push(<code key={key}>{code}</code>);
    else if (label) {
      const child = inline(label, depth + 1, false);
      nodes.push(
        links && /^(https?:\/\/|mailto:)/i.test(href) ? (
          <Link key={key} href={href} target="_blank" rel="noopener noreferrer">
            {child}
          </Link>
        ) : (
          child
        ),
      );
    } else {
      const child = inline(both || bold || strike || italic, depth + 1, links);
      nodes.push(
        both ? (
          <strong key={key}>
            <em>{child}</em>
          </strong>
        ) : bold ? (
          <strong key={key}>{child}</strong>
        ) : strike ? (
          <del key={key}>{child}</del>
        ) : (
          <em key={key}>{child}</em>
        ),
      );
    }
  }
  nodes.push(text.slice(end));
  return nodes;
}

const fence = /^ {0,3}(`{3,}|~{3,})\s*(\S*)/;
const heading = /^ {0,3}(#{1,4})\s+(.+)/;
const rule = /^ {0,3}(-{3,}|\*{3,}|_{3,})\s*$/;
const quote = /^ {0,3}> ?/;
const item = /^(\s*)([-+*]|\d+[.)])\s+(.+)/;
const cells = (line: string) =>
  line
    .trim()
    .replace(/^\||\|$/g, "")
    .split(/(?<!\\)\|/)
    .map((c) => c.trim());
function blocks(lines: string[], depth = 0): ReactNode {
  if (depth >= 8) return lines.join("\n");
  const result: ReactNode[] = [];
  const table = (i: number) =>
    lines[i].includes("|") &&
    !!lines[i + 1]?.includes("|") &&
    cells(lines[i + 1]).every((c) => /^:?-{3,}:?$/.test(c));
  let i = 0;
  while (i < lines.length) {
    const key = i,
      line = lines[i++];
    if (!line.trim()) continue;
    const start = fence.exec(line),
      title = heading.exec(line),
      first = item.exec(line);
    if (start) {
      const close = new RegExp("^ {0,3}" + start[1][0] + "{" + start[1].length + ",}\\s*$");
      while (i < lines.length && !close.test(lines[i])) i++;
      result.push(<CodeBlock key={key} language={start[2]} code={lines.slice(key + 1, i).join("\n")} />);
      i++;
    } else if (title) {
      const H = (["h1", "h2", "h3", "h4"] as const)[title[1].length - 1];
      result.push(<H key={key}>{inline(title[2])}</H>);
    } else if (rule.test(line)) result.push(<hr key={key} />);
    else if (quote.test(line)) {
      while (i < lines.length && quote.test(lines[i])) i++;
      result.push(
        <blockquote key={key}>
          {blocks(
            lines.slice(key, i).map((s) => s.replace(quote, "")),
            depth + 1,
          )}
        </blockquote>,
      );
    } else if (first) {
      const ordered = /^\d/.test(first[2]);
      const List = ordered ? "ol" : "ul";
      const children = [];
      i = key;
      while (i < lines.length) {
        const entry = item.exec(lines[i]);
        if (!entry || entry[1] !== first[1] || /^\d/.test(entry[2]) !== ordered) break;
        const index = i++;
        const nested = [entry[3]];
        while (i < lines.length && lines[i].search(/\S/) > first[1].length)
          nested.push(lines[i++].slice(first[1].length + 1));
        children.push(<li key={index}>{blocks(nested, depth + 1)}</li>);
      }
      result.push(
        <List key={key} start={ordered ? parseInt(first[2], 10) : undefined}>
          {children}
        </List>,
      );
    } else if (table(key)) {
      i++;
      const rows = [];
      while (i < lines.length && lines[i].includes("|")) {
        rows.push(
          <tr key={i}>
            {cells(lines[i++]).map((c, n) => (
              <td key={n}>{inline(c)}</td>
            ))}
          </tr>,
        );
      }
      result.push(
        <div className="oc-table" key={key}>
          <table>
            <thead>
              <tr>
                {cells(line).map((c, n) => (
                  <th key={n}>{inline(c)}</th>
                ))}
              </tr>
            </thead>
            <tbody>{rows}</tbody>
          </table>
        </div>,
      );
    } else {
      while (
        i < lines.length &&
        lines[i].trim() &&
        !table(i) &&
        ![fence, heading, rule, quote, item].some((re) => re.test(lines[i]))
      )
        i++;
      result.push(<p key={key}>{inline(lines.slice(key, i).join("\n"))}</p>);
    }
  }
  return result;
}
export default memo(function MarkdownContent({ text }: { text: string }) {
  return <div className="oc-md">{blocks(text.split(/\r?\n/))}</div>;
});
