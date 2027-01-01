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
import { isTauri } from "../lib/ipc";
import { BRAND } from "../lib/brand";
import type { AppDef, MenuCategoryDef } from "./types";

/**
 * Top-bar menu categories in order: File, Edit, Tools, Network, Intelligence.
 * The brand menu (brand icon) sits to the left of these and opens the all-services overview.
 */
export const MENU_CATEGORIES: MenuCategoryDef[] = [
  {
    id: "file",
    label: "文件",
    description: "打包、解压、对比和校验本地文件",
  },
  {
    id: "edit",
    label: "编辑",
    description: "查看、格式化、校验和转换结构化文档",
  },
  {
    id: "tools",
    label: "工具",
    description: "常用小工具",
  },
  {
    id: "network",
    label: "网络",
    description: "管理下载任务，在局域网内共享文件和服务",
  },
  {
    id: "intelligence",
    label: "智能",
    description: "MCP 服务、AI 工具和自动化工作流",
  },
];

/**
 * The App Matrix catalog. Adding a new app = add it here + a panel in
 * `src/apps/<id>/` + the matching command in `src-tauri` and module in `orion-core`.
 */
const catalog: AppDef[] = [
  {
    id: "quick-pack",
    name: "快速打包",
    subtitle: "打包为 .tar.gz",
    description: "打包为 .tar.gz",
    category: "file",
    icon: "pack",
    tag: "压缩",
  },
  {
    id: "batch-unzip",
    name: "批量解压",
    subtitle: "按数字密码模板批量解压",
    description: "按数字密码模板批量解压",
    category: "file",
    icon: "unzip",
    tag: "批处理",
  },
  {
    id: "file-compare",
    name: "文件对比",
    subtitle: "双栏对比目录与快速同步",
    description: "双栏目录对比、校验、单文件迁移、快速同步与局域网打包共享",
    category: "file",
    icon: "compare",
    tag: "同步",
  },
  {
    id: "file-checksum",
    name: "文件校验",
    subtitle: "计算并比对 MD5 / SHA-256",
    description: "计算并比对 MD5 / SHA-256",
    category: "file",
    icon: "checksum",
    tag: "校验",
  },
  {
    id: "duplicate-files",
    name: "重复文件体检",
    subtitle: "查找并清理重复副本",
    description: "按大小与 SHA-256 扫描重复文件，支持快速预览与安全清理",
    category: "file",
    icon: "duplicate-files",
  },
  {
    id: "large-files",
    name: "大文件体检",
    subtitle: "按大小查看文件排行",
    description: "按体积排行扫描占用空间的大文件，支持快速预览与安全清理",
    category: "file",
    icon: "large-files",
  },
  {
    id: "batch-rename",
    name: "批量重命名",
    subtitle: "按规则预览并重命名",
    description: "参考 PowerToys PowerRename，支持正则、序号枚举、日期变量、实时预览与一键撤销",
    category: "file",
    icon: "batch-rename",
  },
  {
    id: "json-yaml",
    name: "JSON / YAML",
    subtitle: "查看、格式化、校验与互转",
    description: "查看、格式化、校验与互转",
    category: "edit",
    icon: "code",
    tag: "转换",
  },
  {
    id: "qrcode",
    name: "二维码",
    subtitle: "为文本、网址或 WiFi 生成二维码",
    description: "自定义二维码样式，导出 SVG 或 PNG",
    category: "tools",
    icon: "qrcode",
    tag: "二维码",
  },
  {
    id: "mcp-server",
    name: "MCP 服务器",
    subtitle: "向 AI 客户端开放全部工具能力",
    description: "管理本地 MCP 服务，复制连接配置并查看可用工具",
    category: "intelligence",
    icon: "mcp",
  },
  {
    id: "chat-network",
    name: "聊天网络",
    subtitle: "Omini Chat 集中式数据中枢与多中心同步",
    description: "作为 Omini Chat Net 中枢，通过本地 SQLite 管理设备配对、智能体隔离存储、版本冲突处理与多中心同步。",
    category: "intelligence",
    icon: "chat",
    tag: "中枢",
  },
  {
    id: "download-assistant",
    name: "Download Assistant",
    subtitle: "多线程高速下载与种子任务管理",
    description: "基于 aria2 下载引擎，支持 HTTP/HTTPS、磁力链接与 .torrent 种子任务管理。",
    category: "network",
    icon: "download",
    tag: "aria2",
  },
  {
    id: "file-transfer",
    name: "局域网传输",
    subtitle: `${BRAND.ominiNet.name} 互传与 HTTP 扫码共享`,
    description: `使用 ${BRAND.ominiNet.name} 互传文件（兼容 LocalSend 协议），或通过 HTTP 二维码共享文件夹。`,
    category: "network",
    icon: "transfer",
    tag: "局域网",
  },
  {
    id: "port-guard",
    name: "端口监护",
    subtitle: "查看监听端口与占用进程",
    description: "查看本机监听端口与占用进程，支持搜索过滤与一键释放",
    category: "network",
    icon: "port-guard",
  },
  {
    id: "media-transfer",
    name: "Media Transfer",
    subtitle: "批量转换图片与调整尺寸",
    description: "批量转换图片格式（PNG / JPEG / WebP / BMP / ICO）、调整尺寸与清除 EXIF 隐私",
    category: "tools",
    icon: "media-transfer",
  },
  {
    id: "coder",
    name: "Coder",
    subtitle: "编码互转、JWT、时间戳与 UUID",
    description: "Base64 / UTF-8 / Unicode / URL 互转、JWT 解析、UTC 时间戳与时差转换、UUID 生成",
    category: "edit",
    icon: "coder",
  },
];

export const APPS = isTauri() ? catalog : catalog.filter(app => app.id !== "file-transfer");
