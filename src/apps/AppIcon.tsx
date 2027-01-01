import type { ReactElement } from "react";
import {
  Copy24Regular,
  Storage24Regular,
  Rename24Regular,
  Shield24Regular,
  Image24Regular,
  CodeBlock24Regular,
  ArrowDownload24Regular,
  ArrowUpload24Regular,
  DocumentCopyRegular,
  Archive24Regular,
  FolderZip24Regular,
  ShieldCheckmark24Regular,
  ChatMultiple24Regular,
  Code24Regular,
  Sparkle24Regular,
  QrCode24Regular,
} from "@fluentui/react-icons";
import type { IconName } from "./types";

const ICONS: Record<IconName, ReactElement> = {
  "duplicate-files": <Copy24Regular />,
  "large-files": <Storage24Regular />,
  "batch-rename": <Rename24Regular />,
  "port-guard": <Shield24Regular />,
  "media-transfer": <Image24Regular />,
  "coder": <CodeBlock24Regular />,
  chat: <ChatMultiple24Regular />,
  download: <ArrowDownload24Regular />,
  transfer: <ArrowUpload24Regular />,
  compare: <DocumentCopyRegular />,
  pack: <Archive24Regular />,
  unzip: <FolderZip24Regular />,
  checksum: <ShieldCheckmark24Regular />,
  code: <Code24Regular />,
  mcp: <Sparkle24Regular />,
  qrcode: <QrCode24Regular />,
};

/** Fluent system icon for an app tile or header. Size follows the container font-size. */
export default function AppIcon({ name, size = 24 }: { name: IconName; size?: number }) {
  return (
    <span style={{ fontSize: size, lineHeight: 0, display: "inline-flex", alignItems: "center" }}>
      {ICONS[name]}
    </span>
  );
}
