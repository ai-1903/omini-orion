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
import {
  Dropdown,
  Option,
  MessageBar,
  MessageBarBody,
  makeStyles,
  tokens,
} from "@fluentui/react-components";

export const useToolStyles = makeStyles({
  stack: { display: "flex", flexDirection: "column", gap: "16px", minWidth: 0 },
  row: { display: "flex", alignItems: "center", flexWrap: "wrap", gap: "12px" },
  grid: {
    display: "grid",
    gridTemplateColumns: "repeat(auto-fit,minmax(min(100%, max(290px, 45%)),1fr))",
    gap: "16px",
    alignItems: "start",
    "& > *": { minWidth: 0 },
  },
  mono: { fontFamily: tokens.fontFamilyMonospace, fontVariantNumeric: "tabular-nums" },
  table: {
    minWidth: "720px",
    tableLayout: "fixed",
    fontVariantNumeric: "tabular-nums",
    "& td": { paddingTop: "8px", paddingBottom: "8px" },
  },
});

export function Choice({
  label,
  value,
  options,
  onChange,
  width = "100%",
}: {
  label: string;
  value: string;
  options: readonly string[];
  onChange: (value: string) => void;
  width?: string;
}) {
  return (
    <Dropdown
      aria-label={label}
      style={{ width, minWidth: 0 }}
      value={value}
      selectedOptions={[value]}
      onOptionSelect={(_, d) => {
        if (d.optionValue) onChange(d.optionValue);
      }}
    >
      {options.map((v) => (
        <Option key={v} value={v}>
          {v}
        </Option>
      ))}
    </Dropdown>
  );
}

export function Problem({ message }: { message: string }) {
  return message ? (
    <MessageBar intent="error" role="alert">
      <MessageBarBody>{message}</MessageBarBody>
    </MessageBar>
  ) : null;
}
