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
    description: "打包、解压和校验本地文件",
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
    description: "在局域网内共享文件和服务",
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
export const APPS: AppDef[] = [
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
    id: "file-checksum",
    name: "文件校验",
    subtitle: "计算并比对 MD5 / SHA-256",
    description: "计算并比对 MD5 / SHA-256",
    category: "file",
    icon: "checksum",
    tag: "校验",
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
    subtitle: "从文本或链接生成 SVG 二维码",
    description: "从文本或链接生成 SVG 二维码",
    category: "tools",
    icon: "qrcode",
    tag: "SVG",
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
];
