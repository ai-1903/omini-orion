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
export const zones = [
  "UTC",
  "Asia/Shanghai (UTC+8)",
  "Asia/Tokyo (UTC+9)",
  "Europe/London",
  "America/New_York",
  "America/Los_Angeles",
  "本地时区",
];
const cache = new Map<string, Intl.DateTimeFormat>();
export function wall(ms: number, zone: string) {
  let fmt = cache.get(zone);
  if (!fmt) {
    fmt = new Intl.DateTimeFormat("en-GB", {
      timeZone: zone === "本地时区" ? undefined : zone.split(" ")[0],
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      fractionalSecondDigits: 3,
      hourCycle: "h23",
    });
    cache.set(zone, fmt);
  }
  const d = Object.fromEntries(fmt.formatToParts(ms).map((p) => [p.type, p.value]));
  return (
    d.year.padStart(4, "0") +
    "-" +
    d.month +
    "-" +
    d.day +
    "T" +
    d.hour +
    ":" +
    d.minute +
    ":" +
    d.second +
    "." +
    d.fractionalSecond
  );
}
export const offset = (ms: number, zone: string) => Date.parse(wall(ms, zone) + "Z") - ms;
export function instant(value: string, zone: string) {
  if (!/^\d{4}-\d{2}-\d{2}T/.test(value)) return [];
  const naive = Date.parse(value + "Z");
  if (!Number.isFinite(naive)) return [];
  // Check both sides of DST transitions and reject missing wall times.
  const expected = new Date(naive).toISOString().slice(0, -1);
  if (!expected.startsWith(value)) return [];
  return [...new Set([-86400000, 0, 86400000].map((delta) => naive - offset(naive + delta, zone)))]
    .filter((ms) => Number.isFinite(ms) && wall(ms, zone) === expected)
    .sort((a, b) => a - b);
}
