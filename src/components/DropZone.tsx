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
import DeleteButton from "./DeleteButton";
import { useEffect, useId, useRef, useState, type DragEvent } from "react";
import {
  Badge,
  Button,
  Caption1,
  Input,
  Label,
  Text,
  makeStyles,
  mergeClasses,
  motionTokens,
  shorthands,
  tokens,
} from "@fluentui/react-components";
import {
  Add20Regular,
  ArrowUpload24Regular,
  Dismiss16Regular,
  Document20Regular,
  Folder20Regular,
  FolderOpen20Regular,
  Keyboard20Regular,
} from "@fluentui/react-icons";
import { open } from "@tauri-apps/plugin-dialog";
import { isTauri } from "../lib/ipc";
import { RevealPresence, StaggerItem } from "./Motion";

export interface DropZoneProps {
  /** Label shown above the drop zone. */
  scopedDrop?: boolean;
  label: string;
  /** Hint text displayed inside the drop target. */
  hint?: string;
  /** Whether the drop zone accepts files, folders, or both. */
  mode?: "file" | "folder" | "any";
  /** Allow selecting/dropping multiple paths. */
  multiple?: boolean;
  /** Accepted file extensions for browser picker (e.g. ".json,.yaml,.yml"). */
  accept?: string;
  /** Controlled list of selected paths or display names. */
  paths: string[];
  /** Called whenever the path list changes. */
  onChange: (paths: string[]) => void;
  /**
   * Optional callback receiving browser `File` objects when dropped or picked
   * outside Tauri (or inside a webview with HTML5 drag/drop). Useful for
   * previewing file contents or computing client-side checksums.
   */
  onBrowserFiles?: (files: File[]) => void;
  /** Placeholder for the manual path input fallback. */
  manualPlaceholder?: string;
}

const useStyles = makeStyles({
  root: {
    display: "flex",
    flexDirection: "column",
    gap: tokens.spacingVerticalS,
  },
  headerRow: {
    flexWrap: "wrap",
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: tokens.spacingHorizontalS,
  },
  label: {
    fontWeight: tokens.fontWeightSemibold,
    color: tokens.colorNeutralForeground1,
  },
  zone: {
    position: "relative",
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    justifyContent: "center",
    textAlign: "center",
    gap: tokens.spacingVerticalXS,
    padding: `${tokens.spacingVerticalL} ${tokens.spacingHorizontalL}`,
    borderRadius: tokens.borderRadiusLarge,
    ...shorthands.border("1.5px", "dashed", tokens.colorNeutralStroke1),
    backgroundColor: tokens.colorNeutralBackground2,
    cursor: "pointer",
    outlineStyle: "none",
    transitionProperty: "border-color, background-color, transform, box-shadow",
    transitionDuration: `${motionTokens.durationFast}ms`,
    transitionTimingFunction: motionTokens.curveDecelerateMid,
    ":hover": {
      ...shorthands.borderColor(tokens.colorBrandStroke1),
      backgroundColor: tokens.colorBrandBackground2,
      boxShadow: tokens.shadow4,
      transform: "translateY(-1px)",
    },
    ":focus-visible": {
      ...shorthands.borderColor(tokens.colorBrandStroke1),
      boxShadow: `0 0 0 2px ${tokens.colorBrandStroke1}`,
    },
  },
  zoneActive: {
    ...shorthands.border("1.5px", "solid", tokens.colorBrandStroke1),
    backgroundColor: tokens.colorBrandBackground2,
    boxShadow: tokens.shadow8,
    transform: "scale(1.01)",
  },
  iconCircle: {
    width: "44px",
    height: "44px",
    borderRadius: tokens.borderRadiusCircular,
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    backgroundColor: tokens.colorBrandBackground2,
    color: tokens.colorBrandForeground1,
    marginBottom: tokens.spacingVerticalXXS,
    transitionProperty: "transform, background-color, color",
    transitionDuration: `${motionTokens.durationFast}ms`,
    transitionTimingFunction: motionTokens.curveDecelerateMax,
  },
  iconCircleActive: {
    backgroundColor: tokens.colorBrandBackground,
    color: tokens.colorNeutralForegroundOnBrand,
    transform: "translateY(-3px) scale(1.08)",
  },
  primaryText: {
    fontWeight: tokens.fontWeightSemibold,
    color: tokens.colorNeutralForeground1,
  },
  brandLink: {
    color: tokens.colorBrandForeground1,
  },
  hintText: {
    color: tokens.colorNeutralForeground3,
  },
  chipList: {
    display: "flex",
    flexDirection: "column",
    gap: tokens.spacingVerticalXS,
  },
  chip: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: tokens.spacingHorizontalS,
    padding: `${tokens.spacingVerticalXS} ${tokens.spacingHorizontalM}`,
    borderRadius: tokens.borderRadiusMedium,
    ...shorthands.border("1px", "solid", tokens.colorNeutralStroke2),
    backgroundColor: tokens.colorNeutralBackground1,
    transitionProperty: "border-color, background-color",
    transitionDuration: `${motionTokens.durationFaster}ms`,
    ":hover": {
      ...shorthands.borderColor(tokens.colorBrandStroke2),
      backgroundColor: tokens.colorNeutralBackground1Hover,
    },
  },
  chipLeft: {
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalS,
    minWidth: 0,
    flex: 1,
  },
  chipIcon: {
    color: tokens.colorBrandForeground1,
    display: "inline-flex",
    flexShrink: 0,
  },
  chipPath: {
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    fontFamily: tokens.fontFamilyMonospace,
    fontSize: tokens.fontSizeBase200,
    color: tokens.colorNeutralForeground1,
  },
  manualRow: {
    display: "flex",
    gap: tokens.spacingHorizontalS,
    alignItems: "center",
  },
});

export default function DropZone({
  scopedDrop = false,
  label,
  hint,
  mode = "file",
  multiple = false,
  accept,
  paths,
  onChange,
  onBrowserFiles,
  manualPlaceholder,
}: DropZoneProps) {
  const styles = useStyles();
  const target = useRef<HTMLDivElement>(null);
  const inputId = useId();
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const [dragOver, setDragOver] = useState(false);
  const [showManual, setShowManual] = useState(false);
  const [manualValue, setManualValue] = useState("");

  const [pickerError, setPickerError] = useState(false);

  async function browse() {
    if (!isTauri()) {
      fileInputRef.current?.click();
      return;
    }
    setPickerError(false);
    try {
      const selected = await open({ directory: mode === "folder", multiple });
      if (selected !== null) applyPaths(Array.isArray(selected) ? selected : [selected]);
    } catch {
      setPickerError(true);
    }
  }

  // Listen to native Tauri window drag-drop events when running inside the desktop shell.
  useEffect(() => {
    if (!isTauri()) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;

    import("@tauri-apps/api/webview")
      .then(({ getCurrentWebview }) =>
        getCurrentWebview().onDragDropEvent((event) => {
          if (cancelled) return;
          if (scopedDrop && event.payload.type !== "leave") {
            const { x, y } = event.payload.position;
            const hit = document.elementFromPoint(x / window.devicePixelRatio, y / window.devicePixelRatio);
            if (!target.current?.contains(hit)) {
              setDragOver(false);
              return;
            }
          }
          if (event.payload.type === "over") {
            setDragOver(true);
          } else if (event.payload.type === "leave") {
            setDragOver(false);
          } else if (event.payload.type === "drop") {
            setDragOver(false);
            const dropped = event.payload.paths;
            if (dropped.length > 0) {
              applyPaths(dropped);
            }
          }
        }),
      )
      .then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      unlisten?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [multiple, paths, scopedDrop]);

  function applyPaths(next: string[]) {
    const cleaned = next.filter(Boolean);
    if (cleaned.length === 0) return;
    if (multiple) {
      const merged = Array.from(new Set([...paths, ...cleaned]));
      onChange(merged);
    } else {
      onChange([cleaned[0]]);
    }
  }

  function handleBrowserFileList(fileList: FileList | null) {
    if (!fileList || fileList.length === 0) return;
    const files = Array.from(fileList);
    if (mode === "folder") {
      // Extract the root folder name from webkitRelativePath when picking a directory in browser.
      const firstRel = (files[0] as File & { webkitRelativePath?: string }).webkitRelativePath;
      const folderName = firstRel ? firstRel.split("/")[0] : files[0].name;
      applyPaths([folderName]);
    } else {
      const names = files.map((f) => {
        const withPath = f as File & { path?: string };
        return withPath.path || f.name;
      });
      applyPaths(names);
    }
    onBrowserFiles?.(files);
  }

  function handleDragOver(e: DragEvent<HTMLDivElement>) {
    if (!e.dataTransfer?.types?.includes("Files")) return;
    e.preventDefault();
    e.stopPropagation();
    if (!dragOver) setDragOver(true);
  }

  function handleDragLeave(e: DragEvent<HTMLDivElement>) {
    e.preventDefault();
    e.stopPropagation();
    setDragOver(false);
  }

  function handleDrop(e: DragEvent<HTMLDivElement>) {
    e.preventDefault();
    e.stopPropagation();
    setDragOver(false);
    if (e.dataTransfer?.files && e.dataTransfer.files.length > 0) {
      handleBrowserFileList(e.dataTransfer.files);
    }
  }

  function commitManualPath() {
    const trimmed = manualValue.trim();
    if (!trimmed) return;
    applyPaths([trimmed]);
    setManualValue("");
    if (!multiple) setShowManual(false);
  }

  function removePath(target: string) {
    onChange(paths.filter((p) => p !== target));
  }

  const defaultHint =
    hint ??
    (mode === "folder"
      ? "请选择文件夹"
      : multiple
        ? "支持添加多个项目"
        : "请选择文件");

  const folderAttrs =
    mode === "folder"
      ? ({ webkitdirectory: "", directory: "" } as Record<string, string>)
      : {};

  return (
    <div className={styles.root}>
      <div className={styles.headerRow}>
        <Label htmlFor={inputId} weight="semibold" className={styles.label}>
          {label}
        </Label>
        <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
          {paths.length > 0 && (
            <Badge appearance="tint" color="brand" size="small">
              已选 {paths.length} 项
            </Badge>
          )}
          <Button
            appearance="subtle"
            size="small"
            icon={<Keyboard20Regular />}
            onClick={() => setShowManual((v) => !v)}
          >
            {showManual ? "收起输入框" : "输入路径"}
          </Button>
          {multiple && paths.length > 0 && (
            <DeleteButton size="small" message="确定清除全部已选路径吗？" onConfirm={() => onChange([])}>全部清除</DeleteButton>
          )}
        </div>
      </div>

      {pickerError && (
        <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>
          无法打开选择器，请拖入文件或文件夹，或手动输入路径。
        </Text>
      )}

      <input
        onClick={(event) => {
          if (isTauri()) {
            event.preventDefault();
            void browse();
          }
        }}
        id={inputId}
        ref={fileInputRef}
        type="file"
        multiple={multiple || mode === "folder"}
        accept={mode === "folder" ? undefined : accept}
        style={{ display: "none" }}
        onChange={(e) => {
          handleBrowserFileList(e.target.files);
          e.target.value = "";
        }}
        {...folderAttrs}
      />

      <div
        ref={target}
        role="button"
        tabIndex={0}
        aria-label={label}
        className={mergeClasses(styles.zone, dragOver && styles.zoneActive)}
        onClick={browse}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            void browse();
          }
        }}
        onDragEnter={handleDragOver}
        onDragOver={handleDragOver}
        onDragLeave={handleDragLeave}
        onDrop={handleDrop}
      >
        <div className={mergeClasses(styles.iconCircle, dragOver && styles.iconCircleActive)}>
          {mode === "folder" ? <FolderOpen20Regular /> : <ArrowUpload24Regular />}
        </div>
        <Text className={styles.primaryText}>
          {dragOver ? (
            "松开即可添加"
          ) : (
            <>
              拖到此处，或<span className={styles.brandLink}>点击选择</span>
            </>
          )}
        </Text>
        <Caption1 className={styles.hintText}>{defaultHint}</Caption1>
      </div>

      <RevealPresence visible={showManual} unmountOnExit>
        <div className={styles.manualRow}>
          <Input
            style={{ flex: 1, minWidth: 0 }}
            value={manualValue}
            onChange={(_, d) => setManualValue(d.value)}
            placeholder={
              manualPlaceholder ?? (mode === "folder" ? "请输入文件夹路径" : "请输入文件路径")
            }
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                commitManualPath();
              }
            }}
          />
          <Button
            appearance="secondary"
            icon={<Add20Regular />}
            onClick={commitManualPath}
            disabled={!manualValue.trim()}
          >
            添加
          </Button>
        </div>
      </RevealPresence>

      {paths.length > 0 && (
        <div className={styles.chipList}>
          {paths.map((p, idx) => (
            <StaggerItem key={p} delay={Math.min(idx * 25, 150)}>
              <div className={styles.chip}>
                <div className={styles.chipLeft}>
                  <span className={styles.chipIcon}>
                    {mode === "folder" ? <Folder20Regular /> : <Document20Regular />}
                  </span>
                  <span className={styles.chipPath} title={p}>
                    {p}
                  </span>
                </div>
                <DeleteButton message={`确定移除路径「${p}」吗？`}
                  size="small"
                  icon={<Dismiss16Regular />}
                  aria-label={`移除 ${p}`}
                  onConfirm={() => removePath(p)}
                />
              </div>
            </StaggerItem>
          ))}
        </div>
      )}
    </div>
  );
}
