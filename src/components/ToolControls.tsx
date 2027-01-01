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
