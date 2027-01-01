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
import { useMemo, useState } from "react";
import {
  Badge,
  Button,
  Caption1,
  Field,
  Input,
  Spinner,
  Text,
  makeStyles,
  motionTokens,
  shorthands,
  tokens,
} from "@fluentui/react-components";
import {
  Checkmark20Regular,
  CheckmarkCircle24Filled,
  Copy20Regular,
  DismissCircle24Filled,
  ShieldCheckmark20Regular,
} from "@fluentui/react-icons";
import DropZone from "../../components/DropZone";
import { RevealPresence, StaggerItem } from "../../components/Motion";
import { hashBrowserFile, type ChecksumResult } from "../../lib/hash";
import { call, errorText, isTauri } from "../../lib/ipc";

const useStyles = makeStyles({
  root: {
    display: "flex",
    flexDirection: "column",
    gap: tokens.spacingVerticalL,
  },
  hashGrid: {
    display: "flex",
    flexDirection: "column",
    gap: tokens.spacingVerticalS,
  },
  hashRow: {
    flexWrap: "wrap",
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: tokens.spacingHorizontalM,
    padding: `${tokens.spacingVerticalM} ${tokens.spacingHorizontalL}`,
    borderRadius: tokens.borderRadiusMedium,
    ...shorthands.border("1px", "solid", tokens.colorNeutralStroke2),
    backgroundColor: tokens.colorNeutralBackground2,
    transitionProperty: "border-color, background-color",
    transitionDuration: `${motionTokens.durationFast}ms`,
  },
  hashRowMatched: {
    ...shorthands.borderColor(tokens.colorStatusSuccessBorderActive),
    backgroundColor: tokens.colorStatusSuccessBackground1,
  },
  hashMeta: {
    display: "flex",
    flexDirection: "column",
    gap: "4px",
    minWidth: 0,
    flex: "1 1 220px",
  },
  hashLabelRow: {
    flexWrap: "wrap",
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalS,
  },
  hashValue: {
    fontFamily: tokens.fontFamilyMonospace,
    fontSize: tokens.fontSizeBase200,
    wordBreak: "break-all",
    color: tokens.colorNeutralForeground1,
    userSelect: "all",
  },
  compareBanner: {
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalM,
    padding: `${tokens.spacingVerticalM} ${tokens.spacingHorizontalL}`,
    borderRadius: tokens.borderRadiusMedium,
    ...shorthands.border("1px", "solid", tokens.colorNeutralStroke2),
  },
  compareMatch: {
    ...shorthands.borderColor(tokens.colorStatusSuccessBorderActive),
    backgroundColor: tokens.colorStatusSuccessBackground1,
    color: tokens.colorStatusSuccessForeground1,
  },
  compareMismatch: {
    ...shorthands.borderColor(tokens.colorStatusDangerBorderActive),
    backgroundColor: tokens.colorStatusDangerBackground1,
    color: tokens.colorStatusDangerForeground1,
  },
});

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export default function FileChecksumPanel() {
  const styles = useStyles();
  const [paths, setPaths] = useState<string[]>([]);
  const [result, setResult] = useState<ChecksumResult | null>(null);
  const [expected, setExpected] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const [copied, setCopied] = useState<"md5" | "sha256" | null>(null);

  async function computeFromTauriPath(path: string) {
    setErr("");
    setBusy(true);
    try {
      const res = await call<ChecksumResult>("file_checksum", { path });
      setResult(res);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  async function handlePathsChange(next: string[]) {
    setPaths(next);
    if (next.length === 0) {
      setResult(null);
      setErr("");
      return;
    }
    if (isTauri()) {
      await computeFromTauriPath(next[0]);
    }
  }

  async function handleBrowserFiles(files: File[]) {
    const file = files[0];
    if (!file) return;
    setErr("");
    setBusy(true);
    try {
      const res = await hashBrowserFile(file);
      setResult(res);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  async function copyDigest(kind: "md5" | "sha256", value: string) {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(kind);
      setTimeout(() => setCopied((cur) => (cur === kind ? null : cur)), 1600);
    } catch {
      // Clipboard API may be blocked in restricted contexts; text remains selectable.
    }
  }

  const comparison = useMemo(() => {
    const target = expected.trim().toLowerCase();
    if (!target || !result) return null;
    if (target === result.md5.toLowerCase()) {
      return { matched: true as const, algorithm: "MD5" as const };
    }
    if (target === result.sha256.toLowerCase()) {
      return { matched: true as const, algorithm: "SHA-256" as const };
    }
    return { matched: false as const, algorithm: null };
  }, [expected, result]);

  return (
    <div className={styles.root}>
      <DropZone
        label="待校验文件"
        hint="选择文件后自动计算 MD5 和 SHA-256"
        mode="file"
        paths={paths}
        onChange={handlePathsChange}
        onBrowserFiles={handleBrowserFiles}
        manualPlaceholder="输入待校验文件的路径"
      />

      <RevealPresence visible={busy} unmountOnExit>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <Spinner size="tiny" />
          <Text size={300}>正在计算 MD5 和 SHA-256…</Text>
        </div>
      </RevealPresence>

      <RevealPresence visible={Boolean(err)} unmountOnExit>
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          {err}
        </Text>
      </RevealPresence>

      <RevealPresence visible={Boolean(result)} unmountOnExit>
        <div className={styles.hashGrid}>
          {result && (
            <>
              <div style={{ display: "flex", alignItems: "center", flexWrap: "wrap", justifyContent: "space-between" }}>
                <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  <ShieldCheckmark20Regular style={{ color: tokens.colorBrandForeground1 }} />
                  <Text weight="semibold">校验值</Text>
                </div>
                <Caption1 style={{ color: tokens.colorNeutralForeground3 }}>
                  文件大小为 {formatBytes(result.size)}
                </Caption1>
              </div>

              <StaggerItem delay={30}>
                <div
                  className={
                    comparison?.algorithm === "MD5"
                      ? `${styles.hashRow} ${styles.hashRowMatched}`
                      : styles.hashRow
                  }
                >
                  <div className={styles.hashMeta}>
                    <div className={styles.hashLabelRow}>
                      <Badge appearance="tint" color="brand" size="small">
                        MD5
                      </Badge>
                      {comparison?.algorithm === "MD5" && (
                        <Badge appearance="filled" color="success" size="small">
                          一致
                        </Badge>
                      )}
                    </div>
                    <span className={styles.hashValue}>{result.md5}</span>
                  </div>
                  <Button
                    appearance="subtle"
                    icon={copied === "md5" ? <Checkmark20Regular /> : <Copy20Regular />}
                    onClick={() => copyDigest("md5", result.md5)}
                  >
                    {copied === "md5" ? "已复制" : "复制"}
                  </Button>
                </div>
              </StaggerItem>

              <StaggerItem delay={75}>
                <div
                  className={
                    comparison?.algorithm === "SHA-256"
                      ? `${styles.hashRow} ${styles.hashRowMatched}`
                      : styles.hashRow
                  }
                >
                  <div className={styles.hashMeta}>
                    <div className={styles.hashLabelRow}>
                      <Badge appearance="tint" color="brand" size="small">
                        SHA-256
                      </Badge>
                      {comparison?.algorithm === "SHA-256" && (
                        <Badge appearance="filled" color="success" size="small">
                          一致
                        </Badge>
                      )}
                    </div>
                    <span className={styles.hashValue}>{result.sha256}</span>
                  </div>
                  <Button
                    appearance="subtle"
                    icon={copied === "sha256" ? <Checkmark20Regular /> : <Copy20Regular />}
                    onClick={() => copyDigest("sha256", result.sha256)}
                  >
                    {copied === "sha256" ? "已复制" : "复制"}
                  </Button>
                </div>
              </StaggerItem>
            </>
          )}
        </div>
      </RevealPresence>

      <Field
        label="比对校验值"
        hint="输入 32 位 MD5 或 64 位 SHA-256 十六进制值后自动比对"
      >
        <Input
          value={expected}
          onChange={(_, d) => setExpected(d.value)}
          placeholder="粘贴预期的 MD5 或 SHA-256 校验值"
          style={{ fontFamily: tokens.fontFamilyMonospace }}
        />
      </Field>

      <RevealPresence visible={Boolean(comparison)} unmountOnExit>
        <div>
          {comparison && (
            <div
              role="status"
              className={`${styles.compareBanner} ${
                comparison.matched ? styles.compareMatch : styles.compareMismatch
              }`}
            >
              {comparison.matched ? (
                <CheckmarkCircle24Filled />
              ) : (
                <DismissCircle24Filled />
              )}
              <div style={{ display: "flex", flexDirection: "column" }}>
                <Text weight="semibold" style={{ color: "inherit" }}>
                  {comparison.matched
                    ? `校验通过，匹配 ${comparison.algorithm}`
                    : "校验值不一致"}
                </Text>
                <Caption1 style={{ color: "inherit", opacity: 0.9 }}>
                  {comparison.matched
                    ? "输入的校验值与文件的计算结果一致。"
                    : "输入的校验值与文件的 MD5 和 SHA-256 均不一致。"}
                </Caption1>
              </div>
            </div>
          )}
        </div>
      </RevealPresence>
    </div>
  );
}
