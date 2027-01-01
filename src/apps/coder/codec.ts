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
export const formats = ["纯文本", "Base64", "UTF-8 (Hex)", "Unicode (\\uXXXX)", "URL 编码"];
const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const hex = (n: number) => n.toString(16).padStart(2, "0");

function decode(input: string, format: string) {
  switch (format) {
    case formats[1]:
      return decoder.decode(Uint8Array.from(atob(input), (c) => c.charCodeAt(0)));
    case formats[2]: {
      const raw = input.replace(/\s/g, "");
      if (!/^(?:[\da-f]{2})*$/i.test(raw)) throw Error();
      return decoder.decode(Uint8Array.from(raw.match(/../g) ?? [], (v) => parseInt(v, 16)));
    }
    case formats[3]:
      if (!/^(?:\\u[\da-fA-F]{4})*$/.test(input)) throw Error();
      return input.replace(/\\u(.{4})/g, (_, code) => String.fromCharCode(parseInt(code, 16)));
    case formats[4]:
      return decodeURIComponent(input);
    default:
      return input;
  }
}
export function convert(input: string, from: string, to: string) {
  const text = decode(input, from);
  if (/[\uD800-\uDFFF]/u.test(text)) throw Error();
  const bytes = new TextEncoder().encode(text);
  switch (to) {
    case formats[1]: {
      let raw = "";
      for (let i = 0; i < bytes.length; i += 8192)
        raw += String.fromCharCode(...bytes.subarray(i, i + 8192));
      return btoa(raw);
    }
    case formats[2]:
      return Array.from(bytes, hex).join(" ");
    case formats[3]:
      return text
        .split("")
        .map((c) => "\\u" + c.charCodeAt(0).toString(16).padStart(4, "0"))
        .join("");
    case formats[4]:
      return encodeURIComponent(text);
    default:
      return text;
  }
}

export function parseJwt(input: string) {
  const parts = input.trim().split(".");
  if (parts.length !== 3 || parts.some((p) => !/^[\w-]*$/.test(p) || p.length % 4 === 1)) throw Error();
  function json(raw: string) {
    const obj = JSON.parse(decode(raw.replace(/-/g, "+").replace(/_/g, "/"), formats[1]));
    if (!obj || Array.isArray(obj) || typeof obj !== "object") throw Error();
    return obj as Record<string, unknown>;
  }
  const header = json(parts[0]),
    payload = json(parts[1]);
  if (!parts[2] && header.alg !== "none") throw Error();
  const claims = ["iat", "exp", "nbf"].map((k) => {
    const v = payload[k];
    if (v === undefined) return undefined;
    if (typeof v !== "number" || !Number.isFinite(new Date(v * 1000).getTime())) throw Error();
    return v * 1000;
  });
  return { header, payload, signature: parts[2], claims };
}

// Use a monotonic 12-bit counter for UUIDs created within one millisecond.
let last = -1,
  sequence = 0;
export function uuid(v7: boolean) {
  const b = crypto.getRandomValues(new Uint8Array(16));
  if (v7) {
    const now = Date.now();
    if (now > last) {
      last = now;
      sequence = 0;
    } else if (++sequence === 4096) {
      last++;
      sequence = 0;
    }
    for (let i = 0; i < 6; i++) b[i] = Math.floor(last / 256 ** (5 - i)) & 255;
    b[6] = 0x70 | (sequence >> 8);
    b[7] = sequence & 255;
  } else b[6] = (b[6] & 15) | 64;
  b[8] = (b[8] & 63) | 128;
  const raw = Array.from(b, hex).join("");
  return raw.replace(/^(.{8})(.{4})(.{4})(.{4})/, "$1-$2-$3-$4-");
}
