import type { AppDef } from "./types";

/**
 * The App Matrix catalog. Adding a new app = add it here + a panel in
 * `src/apps/<id>/` + the matching command in `src-tauri` and module in `orion-core`.
 */
export const APPS: AppDef[] = [
  {
    id: "file-transfer",
    name: "File Transport",
    subtitle: "Share files over local network",
    icon: "transfer",
  },
  {
    id: "quick-pack",
    name: "Quick Pack",
    subtitle: "Pack into .tar.gz",
    icon: "pack",
  },
  {
    id: "batch-unzip",
    name: "Batch Unzip",
    subtitle: "Unlock with passcode pattern",
    icon: "unzip",
  },
  {
    id: "json-yaml",
    name: "JSON / YAML",
    subtitle: "View, edit, validate, convert",
    icon: "code",
  },
  {
    id: "qrcode",
    name: "QR Code",
    subtitle: "Generate QR codes",
    icon: "qrcode",
  },
];
