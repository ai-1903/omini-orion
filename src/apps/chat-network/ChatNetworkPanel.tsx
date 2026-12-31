import { Badge, Body1, Card, makeStyles, tokens } from "@fluentui/react-components";
import { ChatMultiple24Regular } from "@fluentui/react-icons";

const useStyles = makeStyles({
  card: {
    alignItems: "center",
    textAlign: "center",
    padding: tokens.spacingVerticalXXXL,
    gap: tokens.spacingVerticalM,
    color: tokens.colorNeutralForeground2,
  },
  icon: {
    color: tokens.colorBrandForeground1,
  },
});

export default function ChatNetworkPanel() {
  const styles = useStyles();
  return (
    <Card className={styles.card}>
      <ChatMultiple24Regular className={styles.icon} aria-hidden />
      <Badge appearance="tint" color="brand">即将上线</Badge>
      <Body1>「聊天网络」功能正在规划设计中，敬请期待。</Body1>
    </Card>
  );
}
