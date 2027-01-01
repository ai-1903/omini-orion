// Prepends the standard Apache-2.0 license header to core source files.
// Idempotent: files that already contain a license marker are left untouched.

import { readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

const HEADER = `/*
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
`;

const SKIP_MARKERS = ["Licensed under the Apache License", "SPDX-License-Identifier"];

const TARGETS = [
  { dir: "crates/orion-core/src", exts: [".rs"] },
  { dir: "src-tauri/src", exts: [".rs"] },
  { dir: "src", exts: [".ts", ".tsx"] },
];

async function collectFiles(dir, exts, out) {
  let entries;
  try {
    entries = await readdir(dir, { withFileTypes: true });
  } catch {
    return;
  }
  for (const entry of entries) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      await collectFiles(full, exts, out);
    } else if (exts.includes(path.extname(entry.name))) {
      out.push(full);
    }
  }
}

let added = 0;
let skipped = 0;
const files = [];

for (const target of TARGETS) {
  await collectFiles(path.join(repoRoot, target.dir), target.exts, files);
}

files.sort();

for (const file of files) {
  const content = await readFile(file, "utf8");
  if (SKIP_MARKERS.some((marker) => content.includes(marker))) {
    skipped += 1;
    continue;
  }
  await writeFile(file, HEADER + content, "utf8");
  added += 1;
}

console.log(`License headers: ${added} added, ${skipped} skipped, ${files.length} total.`);
