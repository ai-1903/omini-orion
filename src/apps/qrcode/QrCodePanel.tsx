import { useState } from "react";
import { Button, Field, Input, Text, makeStyles, shorthands, tokens } from "@fluentui/react-components";
import { QrCode24Regular } from "@fluentui/react-icons";
import { RevealPresence } from "../../components/Motion";
import { call, errorText } from "../../lib/ipc";

const useStyles = makeStyles({
  qrBox: {
    width: "min(100%, 240px)",
    boxSizing: "border-box",
    padding: "12px",
    backgroundColor: "#ffffff",
    ...shorthands.border("1px", "solid", tokens.colorNeutralStroke2),
    borderRadius: tokens.borderRadiusMedium,
    boxShadow: tokens.shadow4,
    "& svg": {
      display: "block",
      width: "100%",
      height: "auto",
    },
  },
});

export default function QrCodePanel() {
  const styles = useStyles();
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
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <Field label="文本或链接">
        <Input
          value={text}
          onChange={(_, d) => setText(d.value)}
          placeholder="https://example.com"
        />
      </Field>
      <Field label="尺寸（像素）" style={{ maxWidth: 200 }}>
        <Input
          value={size}
          onChange={(_, d) => setSize(d.value)}
          inputMode="numeric"
          placeholder="256"
        />
      </Field>
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        <Button
          appearance="primary"
          icon={<QrCode24Regular />}
          onClick={generate}
          disabled={!text}
        >
          生成二维码
        </Button>
      </div>

      <RevealPresence visible={Boolean(err)} unmountOnExit>
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          {err}
        </Text>
      </RevealPresence>

      <RevealPresence visible={Boolean(svg)} unmountOnExit>
        <div className={styles.qrBox} dangerouslySetInnerHTML={{ __html: svg }} />
      </RevealPresence>
    </div>
  );
}
