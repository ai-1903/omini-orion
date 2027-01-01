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
export type AppId =
  | "duplicate-files"
  | "large-files"
  | "batch-rename"
  | "port-guard"
  | "media-transfer"
  | "coder"
  | "chat-network"
  | "download-assistant"
  | "file-transfer"
  | "file-compare"
  | "quick-pack"
  | "batch-unzip"
  | "file-checksum"
  | "json-yaml"
  | "qrcode"
  | "mcp-server";

/** Top-level Azure-style menu categories (excluding the Omini overview menu). */
export type MenuCategoryId =
  | "file"
  | "edit"
  | "tools"
  | "network"
  | "intelligence";

/** All clickable items in the Azure-style top bar. */
export type TopMenuId = "omini" | MenuCategoryId;

export type IconName =
  | "duplicate-files"
  | "large-files"
  | "batch-rename"
  | "port-guard"
  | "media-transfer"
  | "coder"
  | "chat"
  | "download"
  | "transfer"
  | "compare"
  | "pack"
  | "unzip"
  | "checksum"
  | "code"
  | "qrcode"
  | "mcp";

export interface AppDef {
  id: AppId;
  name: string;
  subtitle: string;
  description: string;
  category: MenuCategoryId;
  /** Name of the Fluent icon rendered on tiles and headers (see AppIcon.tsx). */
  icon: IconName;
  /** Short badge shown on cards (e.g. "Local", "HTTP", "Hash"). */
  tag?: string;
}

export interface MenuCategoryDef {
  id: MenuCategoryId;
  label: string;
  description: string;
}
