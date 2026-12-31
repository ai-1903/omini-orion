export type AppId =
  | "file-transfer"
  | "quick-pack"
  | "batch-unzip"
  | "json-yaml"
  | "qrcode";

export interface AppDef {
  id: AppId;
  name: string;
  subtitle: string;
  /** Name of the monochrome line icon rendered on the tile (see AppIcon.tsx). */
  icon: IconName;
}

export type IconName =
  | "transfer"
  | "pack"
  | "unzip"
  | "code"
  | "qrcode";
