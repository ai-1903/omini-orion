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
export const labels = {
  string: "文本 (字符串)",
  number: "数字",
  boolean: "布尔值",
  object: "分类目录 {}",
  array: "列表 []",
  null: "空值 (null)",
};
export type Kind = keyof typeof labels;
export interface TreeNode {
  id: number;
  key: string;
  kind: Kind;
  value: string;
  children: TreeNode[];
}

let sequence = 0;
export function createNode(kind: Kind, key = ""): TreeNode {
  return {
    id: ++sequence,
    key,
    kind,
    children: [],
    value: kind === "number" ? "0" : kind === "boolean" ? "false" : "",
  };
}

export function container(node: TreeNode) {
  return node.kind === "object" || node.kind === "array";
}

function uniqueKey(node: TreeNode, base: string) {
  const keys = new Set(node.children.map((child) => child.key));
  let key = base;
  for (let i = 2; keys.has(key); i++) key = base + i;
  return key;
}

export function append(node: TreeNode) {
  const key = uniqueKey(node, "新属性");
  return { ...node, children: [...node.children, createNode("string", key)] };
}

// Validate first, then retain numeric lexemes and the order of integer-like keys.
export function parseTree(json: string) {
  JSON.parse(json);
  const parts = json.match(/"(?:\\.|[^"\\])*"|[{}[\]]|[^\s,:"{}[\]]+/g)!;
  let i = 0;
  function read(key: string): TreeNode {
    const token = parts[i++];
    if (token === "{" || token === "[") {
      const object = token === "{";
      const node = createNode(object ? "object" : "array", key);
      const keys = new Set<string>();
      while (parts[i] !== (object ? "}" : "]")) {
        const name = object ? JSON.parse(parts[i++]) : String(node.children.length);
        if (keys.has(name)) throw new Error(`属性名「${name}」重复`);
        keys.add(name);
        node.children.push(read(name));
      }
      i++;
      return node;
    }
    const kind = token.startsWith('"')
      ? "string"
      : token === "null"
        ? "null"
        : token === "true" || token === "false"
          ? "boolean"
          : "number";
    return { ...createNode(kind, key), value: kind === "string" ? JSON.parse(token) : token };
  }
  return read("");
}

export function serialize(node: TreeNode, indent = ""): string {
  if (node.kind === "string") return JSON.stringify(node.value);
  if (node.kind === "null") return "null";
  if (node.kind === "boolean") return node.value;
  if (node.kind === "number") {
    if (!/^-?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?$/.test(node.value))
      throw new Error(`请为「${node.key || "根节点"}」输入有效数字`);
    return node.value;
  }
  const object = node.kind === "object";
  const keys = new Set<string>();
  const pad = indent + "  ";
  const rows = node.children.map((child) => {
    if (object && keys.has(child.key)) throw new Error(`属性名「${child.key}」重复`);
    keys.add(child.key);
    return pad + (object ? JSON.stringify(child.key) + ": " : "") + serialize(child, pad);
  });
  const body = rows.length ? "\n" + rows.join(",\n") + "\n" + indent : "";
  return object ? "{" + body + "}" : "[" + body + "]";
}

// The insertion slot is measured before removal, including for sibling moves.
export function moveNode(root: TreeNode, id: number, destination: number, slot: number) {
  let moved: TreeNode | undefined;
  let origin: number | undefined;
  function detach(node: TreeNode): TreeNode {
    const index = node.children.findIndex((child) => child.id === id);
    if (index >= 0) {
      origin = node.id;
      moved = node.children[index];
      if (destination === origin && index < slot) slot--;
      return { ...node, children: node.children.filter((child) => child.id !== id) };
    }
    return updateChild(node, detach);
  }
  function insert(node: TreeNode): TreeNode {
    if (node.id !== destination) return updateChild(node, insert);
    if (!moved || !container(node)) return node;
    const child =
      node.kind === "object" && origin !== destination
        ? { ...moved, key: uniqueKey(node, moved.key) }
        : moved;
    const children = [...node.children];
    children.splice(slot, 0, child);
    return { ...node, children };
  }
  const detached = detach(root);
  if (!moved) return root;
  const result = insert(detached);
  // A destination in the detached subtree is unreachable. Keep the original tree.
  return result === detached ? root : result;
}

function updateChild(node: TreeNode, visit: (child: TreeNode) => TreeNode): TreeNode {
  for (const [index, child] of node.children.entries()) {
    const next = visit(child);
    if (next !== child) {
      const children = [...node.children];
      children[index] = next;
      return { ...node, children };
    }
  }
  return node;
}
