#!/usr/bin/env node
/**
 * Auto-maintained Open Source Licenses generator.
 *
 * Inspects both ecosystems automatically:
 *  - npm: direct dependencies + key devDependencies from package.json,
 *    resolved via node_modules/<pkg>/package.json
 *  - cargo: direct dependencies of workspace members (omini-orion, orion-core),
 *    resolved via `cargo metadata --format-version 1`
 *  - sidecar: bundled external binaries (aria2c), always declared
 *
 * Output: src/assets/licenses.json
 *
 * Usage: node scripts/generate-licenses.mjs
 */

import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const OUTPUT_PATH = join(ROOT, "src", "assets", "licenses.json");

// Key devDependencies that ship runtime-relevant tooling worth crediting.
const KEY_DEV_DEPENDENCIES = new Set([
  "vite",
  "typescript",
  "@tauri-apps/cli",
  "@vitejs/plugin-react",
]);

const FALLBACK_LICENSE = "See repository";

/** Normalize a repository/homepage string into a browsable URL. */
function normalizeUrl(raw) {
  if (!raw || typeof raw !== "string") return "";
  let url = raw.trim();
  // git+https://github.com/foo/bar.git -> https://github.com/foo/bar
  url = url.replace(/^git\+/, "");
  // git://github.com/foo/bar -> https://github.com/foo/bar
  if (url.startsWith("git://")) url = "https://" + url.slice("git://".length);
  // github:user/repo shorthand
  if (/^github:/.test(url)) url = "https://github.com/" + url.slice(7);
  // scp-style git@github.com:owner/repo
  const scp = url.match(/^git@([^:]+):(.+)$/);
  if (scp) url = `https://${scp[1]}/${scp[2]}`;
  url = url.replace(/\.git$/, "");
  if (!/^https?:\/\//.test(url)) return "";
  return url;
}

/** Pick the best available URL from repository / homepage fields. */
function pickUrl(fields = {}) {
  const repo =
    typeof fields.repository === "string"
      ? fields.repository
      : fields.repository?.url;
  return normalizeUrl(repo) || normalizeUrl(fields.homepage) || "";
}

/** Read and parse a JSON file; returns null when unreadable. */
function readJson(path) {
  try {
    return JSON.parse(readFileSync(path, "utf8"));
  } catch {
    return null;
  }
}

/** Collect npm package entries from package.json + node_modules. */
function collectNpmPackages() {
  const pkg = readJson(join(ROOT, "package.json"));
  if (!pkg) {
    console.warn("[npm] package.json not found; skipping npm licenses.");
    return [];
  }

  const names = new Set([
    ...Object.keys(pkg.dependencies ?? {}),
    ...Object.keys(pkg.devDependencies ?? {}).filter((name) =>
      KEY_DEV_DEPENDENCIES.has(name),
    ),
  ]);

  const entries = [];
  for (const name of [...names].sort()) {
    const meta = readJson(join(ROOT, "node_modules", name, "package.json"));
    if (!meta) {
      console.warn(`[npm] ${name}: not installed under node_modules; skipped.`);
      continue;
    }
    entries.push({
      name: meta.name ?? name,
      version: meta.version ?? "0.0.0",
      ecosystem: "npm",
      license:
        typeof meta.license === "string"
          ? meta.license
          : meta.license?.type || FALLBACK_LICENSE,
      description: meta.description ?? "",
      url: pickUrl(meta),
    });
  }
  return entries;
}

/** Run cargo metadata and return the parsed object. */
function runCargoMetadata() {
  const stdout = execFileSync(
    "cargo",
    ["metadata", "--format-version", "1"],
    {
      cwd: ROOT,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
      // Full dependency metadata can exceed Node's default 1 MB buffer.
      maxBuffer: 64 * 1024 * 1024,
    },
  );
  return JSON.parse(stdout);
}

/** Collect cargo direct-dependency entries via cargo metadata. */
function collectCargoPackages() {
  let metadata;
  try {
    metadata = runCargoMetadata();
  } catch (error) {
    console.warn(
      `[cargo] cargo metadata failed (${error.message}); skipping cargo licenses.`,
    );
    return [];
  }

  const packagesById = new Map(metadata.packages.map((p) => [p.id, p]));
  const workspaceIds = new Set(metadata.workspace_members);

  // Direct dependencies = union of resolve node deps for workspace members.
  const directDepIds = new Set();
  for (const node of metadata.resolve?.nodes ?? []) {
    if (!workspaceIds.has(node.id)) continue;
    for (const dep of node.deps ?? []) directDepIds.add(dep.pkg);
  }

  const entries = [];
  for (const id of directDepIds) {
    const dep = packagesById.get(id);
    if (!dep) continue;
    entries.push({
      name: dep.name,
      version: dep.version,
      ecosystem: "cargo",
      license:
        (typeof dep.license === "string" && dep.license) ||
        (Array.isArray(dep.license) && dep.license.join(" OR ")) ||
        FALLBACK_LICENSE,
      description: dep.description ?? "",
      url: pickUrl(dep),
    });
  }
  return entries;
}

/** Detect the local aria2c version; falls back to a minimum-version label. */
function detectAria2Version() {
  const candidates = [
    join(ROOT, "src-tauri", "binaries", "aria2c-aarch64-apple-darwin"),
    join(ROOT, "src-tauri", "binaries", "aria2c-x86_64-apple-darwin"),
    "aria2c",
  ];
  for (const bin of candidates) {
    try {
      const stdout = execFileSync(bin, ["--version"], {
        encoding: "utf8",
        stdio: ["ignore", "pipe", "pipe"],
        timeout: 5000,
      });
      const match = stdout.match(/aria2 version ([0-9][0-9A-Za-z.+-]*)/i);
      if (match) return match[1];
    } catch {
      // Try the next candidate.
    }
  }
  return "1.37+";
}

/** Collect bundled external-binary entries (always included). */
function collectSidecarPackages() {
  return [
    {
      name: "aria2",
      version: detectAria2Version(),
      ecosystem: "sidecar",
      license: "GPL-2.0-or-later",
      description:
        "External sidecar download engine invoked over localhost JSON-RPC 2.0 (separate process, not statically linked).",
      url: "https://github.com/aria2/aria2",
    },
  ];
}

/** Deduplicate by ecosystem:name, sort, and validate entries. */
function normalizePackages(entries) {
  const byKey = new Map();
  for (const entry of entries) {
    const key = `${entry.ecosystem}:${entry.name}`;
    if (!entry.name || !entry.version) continue;
    if (!byKey.has(key)) byKey.set(key, entry);
  }
  return [...byKey.values()]
    .map((entry) => ({
      ...entry,
      license: entry.license || FALLBACK_LICENSE,
    }))
    .sort(
      (a, b) =>
        a.ecosystem.localeCompare(b.ecosystem) ||
        a.name.localeCompare(b.name),
    );
}

function main() {
  const packages = normalizePackages([
    ...collectNpmPackages(),
    ...collectCargoPackages(),
    ...collectSidecarPackages(),
    {
      name: "Maple Mono CN",
      version: "7.9",
      ecosystem: "font",
      license: "OFL-1.1",
      description: "Bundled Medium Regular and Medium Italic font files.",
      url: "https://github.com/subframe7536/maple-font",
      notice: readFileSync(join(ROOT, "src/assets/fonts/MapleMono-LICENSE.txt"), "utf8"),
    },
  ]);

  const output = {
    generatedAt: new Date().toISOString(),
    packages,
  };

  mkdirSync(dirname(OUTPUT_PATH), { recursive: true });
  writeFileSync(OUTPUT_PATH, JSON.stringify(output, null, 2) + "\n", "utf8");

  const npmCount = packages.filter((p) => p.ecosystem === "npm").length;
  const cargoCount = packages.filter((p) => p.ecosystem === "cargo").length;
  const sidecarCount = packages.filter((p) => p.ecosystem === "sidecar").length;
  console.log(
    `Wrote ${OUTPUT_PATH}\n  npm: ${npmCount} packages, cargo: ${cargoCount} packages, sidecar: ${sidecarCount} binaries`,
  );
}

main();
