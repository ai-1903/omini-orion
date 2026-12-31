import { useState } from "react";
import { Button, Field, Input, Text, tokens } from "@fluentui/react-components";
import { QrCode24Regular } from "@fluentui/react-icons";
import { call, errorText } from "../../lib/ipc";

export default function QrCodePanel() {
  const [text, setText] = useState("");
  const [size, setSize] = useState("256");
  const [svg, setSvg] = useState("");
  const [err, setErr] = useState("");

  async function generate() {
    setErr("");
    try {
      const s = await call<string>("qrcode_svg", {
        text,
        size: size.trim() ? Number(size) : null,
      });
      setSvg(s);
    } catch (e) {
      setErr(errorText(e));
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      <Field label="Text or URL">
        <Input
          value={text}
          onChange={(_, d) => setText(d.value)}
          placeholder="https://example.com"
        />
      </Field>
      <Field label="Size in pixels" style={{ maxWidth: 200 }}>
        <Input
          value={size}
          onChange={(_, d) => setSize(d.value)}
          inputMode="numeric"
          placeholder="256"
        />
      </Field>
      <div style={{ display: "flex", gap: 8 }}>
        <Button
          appearance="primary"
          icon={<QrCode24Regular />}
          onClick={generate}
          disabled={!text}
        >
          Generate
        </Button>
      </div>
      {err && (
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          {err}
        </Text>
      )}
      {svg && (
        <div
          style={{
            width: 220,
            padding: 10,
            background: "#fff",
            border: `1px solid ${tokens.colorNeutralStroke2}`,
            borderRadius: tokens.borderRadiusMedium,
          }}
          dangerouslySetInnerHTML={{ __html: svg }}
        />
      )}
    </div>
  );
}
