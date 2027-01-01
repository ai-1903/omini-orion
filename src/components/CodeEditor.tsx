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
import { useMemo, useRef } from "react";
import { Textarea } from "@fluentui/react-components";
import "./CodeEditor.css";

const keywords = new Set(
  "as async await break case catch class const continue default def do else enum export extends false finally fn for from func function go if impl import in interface let match mod mut new nil none null of package private pub public return static struct switch throw true try type use var void while yield int char bool string double float auto long include namespace using select where and or insert into values update set delete join on order by group limit create table is not then fi done echo".split(
    " ",
  ),
);
function highlight(source: string, lang: string) {
  if (lang === "纯文本" || source.length > 250000) return source;
  const comments =
    lang === "Markdown"
      ? /^#{1,6} .*|\*\*[^*\n]+\*\*|\[[^\]\n]+\]\([^)\n]+\)/
      : lang === "HTML"
        ? /<!--[\s\S]*?-->|<\/?[\w:-]+/
        : ["Python", "Shell", "TOML", "YAML"].includes(lang)
          ? /#.*/
          : lang === "SQL"
            ? /--.*|\/\*[\s\S]*?\*\//
            : lang === "CSS"
              ? /\/\*[\s\S]*?\*\/|#[\da-fA-F]+/
              : /\/\/.*|\/\*[\s\S]*?\*\//;
  const pattern = new RegExp(
    "(" +
      comments.source +
      ")|" +
      /("(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`)|(-?\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b)|([\w$-]+)/.source,
    "gm",
  );
  const parts = [];
  let start = 0;
  for (const m of source.matchAll(pattern)) {
    const i = m.index!,
      word = m[0],
      end = i + word.length;
    const color = m[1]
      ? lang === "Markdown" || (word.startsWith("<") && !word.startsWith("<!--"))
        ? "var(--code-key)"
        : "var(--code-comment)"
      : m[3]
        ? "var(--code-number)"
        : /^[ \t]*[:=]/.test(source.slice(end, end + 32))
          ? "var(--code-key)"
          : m[2]
            ? "var(--code-string)"
            : /^[A-Z]\w*$/.test(word) && !["JSON", "YAML", "SQL"].includes(lang)
              ? "var(--code-key)"
              : keywords.has(word.toLowerCase())
              ? "var(--code-keyword)"
              : null;
    if (!color) continue;
    parts.push(
      source.slice(start, i),
      <span key={i} style={{ color }}>
        {word}
      </span>,
    );
    start = end;
  }
  return (
    <>
      {parts}
      {source.slice(start)}
    </>
  );
}

interface Props {
  label: string;
  language: string;
  value: string;
  disabled?: boolean;
  onChange: (value: string) => void;
  onCursor?: (offset: number) => void;
}

export default function CodeEditor({ label, language, value, disabled, onChange, onCursor }: Props) {
  const gutter = useRef<HTMLPreElement>(null);
  const code = useRef<HTMLPreElement>(null);
  const highlighted = useMemo(() => highlight(value, language), [value, language]);
  const lines = useMemo(
    () =>
      value
        .split("\n")
        .map((_, i) => i + 1)
        .join("\n"),
    [value],
  );
  return (
    <div className="omini-source">
      <pre aria-hidden ref={gutter}>
        {lines}
      </pre>
      <div>
        <pre aria-hidden ref={code}>
          <code>
            {highlighted}
            {"\n"}
          </code>
        </pre>
        <Textarea
          appearance="filled-lighter"
          resize="none"
          aria-label={label}
          disabled={disabled}
          value={value}
          onChange={(_, d) => onChange(d.value)}
          textarea={{
            wrap: "off",
            spellCheck: false,
            autoCapitalize: "off",
            autoCorrect: "off",
            onSelect: (e) => {
              const t = e.currentTarget;
              onCursor?.(t.selectionDirection === "backward" ? t.selectionStart : t.selectionEnd);
            },
            onScroll: (e) => {
              const t = e.currentTarget;
              if (code.current)
                code.current.style.transform = `translate(${-t.scrollLeft}px,${-t.scrollTop}px)`;
              if (gutter.current) gutter.current.style.transform = `translateY(${-t.scrollTop}px)`;
            },
          }}
        />
      </div>
    </div>
  );
}
