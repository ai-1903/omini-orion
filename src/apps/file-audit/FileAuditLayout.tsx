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
import { useState } from "react";
import {
  Badge,
  Button,
  Caption1,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Field,
  Input,
  MessageBar,
  Text,
  makeStyles,
  tokens,
} from "@fluentui/react-components";
import {
  ArchiveRegular,
  CodeRegular,
  DocumentRegular,
  DocumentTextRegular,
  ImageRegular,
  MusicNote2Regular,
  VideoRegular,
  FolderOpenRegular,
  OpenRegular,
  EditRegular,
  EyeRegular,
  SearchRegular,
} from "@fluentui/react-icons";
import { convertFileSrc } from "@tauri-apps/api/core";
import DeleteButton from "../../components/DeleteButton";
import PathPickerField from "../../components/PathPickerField";
import { call, errorText } from "../../lib/ipc";
import { formatSize } from "../../lib/ominiNet";
import { createViewCache } from "../../lib/viewCache";

const icons = {
  code: CodeRegular,
  image: ImageRegular,
  archive: ArchiveRegular,
  document: DocumentTextRegular,
  audio: MusicNote2Regular,
  video: VideoRegular,
  other: DocumentRegular,
};
type FileInfo = {
  fullPath: string;
  fileName: string;
  modifiedMs: number;
  sizeBytes: number;
  fileType: keyof typeof icons;
};
type Results = { totalScanned?: number; bytes: number; groups: FileInfo[][] };
function auditCache(minimum: string) {
  return createViewCache({
    dir: "",
    minimum,
    rankLimit: "100",
    results: undefined as Results | undefined,
    busy: false,
    error: "",
    limit: 50,
  });
}
const views = { duplicate: auditCache("0"), large: auditCache("100") };
const useStyles = makeStyles({
  row: { display: "flex", flexWrap: "wrap", alignItems: "center", gap: "8px" },
  file: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    gap: "12px",
    padding: "12px 0",
    borderBottom: `1px solid ${tokens.colorNeutralStroke2}`,
  },
  info: { display: "grid", gap: "4px", flex: "1 1 310px", minWidth: 0 },
  group: {
    padding: "8px 12px",
    backgroundColor: tokens.colorBrandBackground2,
    color: tokens.colorBrandForeground2,
    borderRadius: tokens.borderRadiusMedium,
  },
  media: { display: "block", width: "100%", maxHeight: "68vh", objectFit: "contain" },
});

function Lightbox({ file, close }: { file: FileInfo; close: () => void }) {
  const styles = useStyles();
  const [failed, setFailed] = useState(false);
  const src = convertFileSrc(file.fullPath);
  return (
    <Dialog
      open
      onOpenChange={(_, d) => {
        if (!d.open) close();
      }}
    >
      <DialogSurface style={{ maxWidth: "min(90vw, 1100px)" }}>
        <DialogBody>
          <DialogTitle style={{ overflowWrap: "anywhere" }}>{file.fileName}</DialogTitle>
          <DialogContent>
            {failed ? (
              <MessageBar intent="warning">无法预览此文件，请尝试使用默认方式打开。</MessageBar>
            ) : file.fileType === "image" ? (
              <img className={styles.media} alt={file.fileName} src={src} onError={() => setFailed(true)} />
            ) : (
              <video className={styles.media} controls autoPlay src={src} onError={() => setFailed(true)} />
            )}
          </DialogContent>
          <DialogActions>
            <Button onClick={close}>关闭</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

export default function FileAuditLayout({ mode }: { mode: keyof typeof views }) {
  const useView = views[mode];
  const [{ dir, minimum, rankLimit, results, busy, error, limit }, update] = useView();
  const [preview, setPreview] = useState<FileInfo>();
  const styles = useStyles();
  const duplicate = mode === "duplicate";
  const valid =
    minimum !== "" &&
    Number.isSafeInteger(Number(minimum)) &&
    Number(minimum) >= 0 &&
    (duplicate || (Number.isSafeInteger(Number(rankLimit)) && Number(rankLimit) > 0));
  async function run(job: () => Promise<unknown>) {
    update({ busy: true, error: "" });
    try {
      await job();
    } catch (e) {
      update({ error: errorText(e) });
    } finally {
      update({ busy: false });
    }
  }
  async function scan() {
    update({ results: undefined, limit: 50 });
    if (duplicate) {
      const data = await call<{ totalWastedBytes: number; groups: { files: FileInfo[] }[] }>(
        "audit_scan_duplicates",
        { rootDir: dir, minSizeBytes: Number(minimum) },
      );
      update({ results: { bytes: data.totalWastedBytes, groups: data.groups.map((g) => g.files) } });
    } else {
      const data = await call<{ totalScanned: number; totalMatchedBytes: number; files: FileInfo[] }>(
        "audit_scan_large_files",
        { rootDir: dir, minSizeMb: Number(minimum), limit: Number(rankLimit) },
      );
      update({
        results: { totalScanned: data.totalScanned, bytes: data.totalMatchedBytes, groups: [data.files] },
      });
    }
  }
  async function remove(file: FileInfo) {
    if (!results) return;
    await call("audit_delete_file", { path: file.fullPath });
    const groups = results.groups
      .map((group) => group.filter((f) => f.fullPath !== file.fullPath))
      .filter((group) => !duplicate || group.length > 1);
    update({ results: { ...results, bytes: results.bytes - file.sizeBytes, groups } });
  }
  function row(file: FileInfo, index: number) {
    const Icon = icons[file.fileType] ?? DocumentRegular;
    const open = (cmd: string) => run(() => call(cmd, { path: file.fullPath }));
    return (
      <div className={styles.file} key={file.fullPath}>
        {!duplicate && <Badge appearance="tint">{index + 1}</Badge>}
        <Icon fontSize={24} color={tokens.colorBrandForeground1} />
        <div className={styles.info}>
          <Text weight="semibold">{file.fileName}</Text>
          <Caption1>
            修改日期 {new Date(file.modifiedMs).toLocaleString("zh-CN")}　大小 {formatSize(file.sizeBytes)}
          </Caption1>
          <Caption1 data-selectable="true" style={{ color: tokens.colorNeutralForeground3 }}>
            路径 {file.fullPath}
          </Caption1>
        </div>
        <div className={styles.row}>
          <Button
            size="small"
            icon={<EyeRegular />}
            disabled={busy || !["image", "video"].includes(file.fileType)}
            onClick={() => setPreview(file)}
          >
            快速预览
          </Button>
          <Button
            size="small"
            icon={<FolderOpenRegular />}
            disabled={busy}
            title="在访达 / 文件资源管理器中显示"
            aria-label="在访达 / 文件资源管理器中显示"
            onClick={() => open("reveal_in_file_manager")}
          />
          <Button
            size="small"
            icon={<OpenRegular />}
            disabled={busy}
            onClick={() => open("open_with_default_app")}
          >
            默认方式打开
          </Button>
          <Button
            size="small"
            icon={<EditRegular />}
            disabled={busy}
            onClick={() => open("open_omini_editor_window")}
          >
            编辑
          </Button>
          <DeleteButton
            size="small"
            disabled={busy}
            message={`确定删除「${file.fullPath}」吗？此操作无法撤销。`}
            onConfirm={() => run(() => remove(file))}
          >
            删除
          </DeleteButton>
        </div>
      </div>
    );
  }
  const groups = results?.groups ?? [];
  const count = groups.reduce((n, g) => n + g.length, 0);
  let remaining = limit;
  return (
    <>
      <div className={styles.row} style={{ alignItems: "flex-end" }}>
        <div style={{ flex: "1 1 320px" }}>
          <PathPickerField
            mode="folder"
            label="扫描目录"
            disabled={busy}
            value={dir}
            onChange={(dir) => update({ dir, results: undefined, error: "" })}
          />
        </div>
        <Field label={duplicate ? "最小文件大小（字节）" : "最小文件大小（MB）"}>
          <Input
            style={{ width: 160 }}
            type="number"
            min={0}
            disabled={busy}
            value={minimum}
            onChange={(_, d) => update({ minimum: d.value, results: undefined, error: "" })}
          />
        </Field>
        {!duplicate && (
          <Field label="排行上限">
            <Input
              style={{ width: 100 }}
              type="number"
              min={1}
              disabled={busy}
              value={rankLimit}
              onChange={(_, d) => update({ rankLimit: d.value, results: undefined, error: "" })}
            />
          </Field>
        )}
        <Button
          appearance="primary"
          icon={<SearchRegular />}
          disabled={busy || !dir.trim() || !valid}
          onClick={() => run(scan)}
        >
          {busy ? "处理中…" : "开始扫描"}
        </Button>
      </div>
      {!valid && <Caption1>文件大小须为非负整数。{!duplicate && "排行上限须为正整数。"}</Caption1>}
      {error && <MessageBar intent="error">{error}</MessageBar>}
      {results && (
        <div className={styles.row}>
          <Badge appearance="tint">
            {duplicate ? "组内文件总数" : "扫描文件总数"} {results.totalScanned ?? count}
          </Badge>
          <Badge appearance="tint" color="informative">
            {duplicate ? `${groups.length} 组重复文件` : `显示 ${count} 个文件`}
          </Badge>
          <Badge appearance="tint" color="warning">
            {duplicate ? "可释放" : "匹配总大小"} {formatSize(results.bytes)}
          </Badge>
        </div>
      )}
      {!count && !busy && !error && (
        <Text align="center" style={{ padding: 24, color: tokens.colorNeutralForeground3 }}>
          {results?.bytes
            ? "当前排行已清空，请重新扫描以更新结果。"
            : results
              ? "未找到符合条件的文件"
              : "选择扫描目录并设置最小文件大小后，点击「开始扫描」。"}
        </Text>
      )}
      <div style={{ maxHeight: "58vh", overflowY: "auto" }}>
        {groups.slice(0, limit).map((group, i) => {
          if (remaining <= 0 || !group.length) return null;
          const visible = group.slice(0, remaining);
          remaining -= visible.length;
          return (
            <div key={group[0].fullPath}>
              {duplicate && (
                <div className={styles.group}>
                  第 {i + 1} 组 · {group.length} 个相同文件 · 可释放{" "}
                  {formatSize((group.length - 1) * group[0].sizeBytes)}
                </div>
              )}
              {visible.map(row)}
            </div>
          );
        })}
        {count > limit && (
          <Button onClick={() => update({ limit: limit + 50 })}>显示更多（剩余 {count - limit} 个）</Button>
        )}
      </div>
      {preview && <Lightbox file={preview} close={() => setPreview(undefined)} />}
    </>
  );
}
