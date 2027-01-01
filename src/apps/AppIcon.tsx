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
