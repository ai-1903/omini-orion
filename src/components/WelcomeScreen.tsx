import { Button, Text, Title1, makeStyles, tokens } from "@fluentui/react-components";
import { ArrowRight20Regular } from "@fluentui/react-icons";
import icon from "../assets/app-icon.png";
import logo from "../assets/logo.svg";
import { BRAND } from "../lib/brand";
import { PageEnter } from "./Motion";

const useStyles = makeStyles({
  page: {
    minHeight: "100vh", boxSizing: "border-box", padding: "32px",
    display: "flex", flexDirection: "column", alignItems: "center",
    justifyContent: "center", gap: "24px", textAlign: "center",
    backgroundImage: "radial-gradient(ellipse at top, #e5f2ff, #fff 70%)",
  },
  brand: {
    display: "flex", alignItems: "center", gap: "6px", padding: "5px 16px",
    borderRadius: tokens.borderRadiusCircular, backgroundColor: "#0F6CBD",
    color: tokens.colorNeutralForegroundOnBrand, fontWeight: 600, letterSpacing: "1px",
  },
});

export default function WelcomeScreen({ onStart, saving, error }: {
  onStart: () => void; saving: boolean; error: string;
}) {
  const styles = useStyles();
  return (
    <PageEnter>
      <main className={styles.page}>
        <img src={icon} width={112} height={112} alt="" style={{ borderRadius: "22%", boxShadow: tokens.shadow8 }} />
        <div className={styles.brand}>
          <img src={logo} alt={BRAND.org.name} height={24} />
          {BRAND.product.name.slice(BRAND.org.name.length).trim()}
        </div>
        <Title1 as="h1">一切顺手的效率工具，汇聚于此</Title1>
        <Text size={400} style={{ maxWidth: 560, lineHeight: 1.9, color: tokens.colorNeutralForeground2 }}>
          从跨设备局域网极速互传，到文件打包解压、完整性校验与个性化二维码，{BRAND.product.name} 将日常高频工具收拢为一处。轻巧安静、开箱即用，把繁琐留给系统，把专注还给你。
        </Text>
        <Button appearance="primary" size="large" icon={<ArrowRight20Regular />} iconPosition="after"
          disabled={saving} onClick={onStart}>开始使用</Button>
        {error && <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>{error}</Text>}
      </main>
    </PageEnter>
  );
}
