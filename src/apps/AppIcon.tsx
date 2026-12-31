import type { ReactElement } from "react";
import {
  ArrowUpload24Regular,
  Archive24Regular,
  FolderZip24Regular,
  Code24Regular,
  QrCode24Regular,
} from "@fluentui/react-icons";
import type { IconName } from "./types";

const ICONS: Record<IconName, ReactElement> = {
  transfer: <ArrowUpload24Regular />,
  pack: <Archive24Regular />,
  unzip: <FolderZip24Regular />,
  code: <Code24Regular />,
  qrcode: <QrCode24Regular />,
};

/** Monochrome Fluent icon for an app tile. Size follows the parent's font-size. */
export default function AppIcon({ name, size = 28 }: { name: IconName; size?: number }) {
  return <span style={{ fontSize: size, lineHeight: 0, display: "inline-flex" }}>{ICONS[name]}</span>;
}
