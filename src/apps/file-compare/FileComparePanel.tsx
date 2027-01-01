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
import { createViewCache } from "../../lib/viewCache";
import { useState } from "react";
import {
  Badge,
  Button,
  Caption1,
  Dialog,
  DialogSurface,
  DialogBody,
  DialogTitle,
  DialogContent,
  DialogActions,
  Menu,
  MenuTrigger,
  MenuPopover,
  MenuList,
  MenuItem,
  MessageBar,
  Text,
  ToggleButton,
  tokens,
} from "@fluentui/react-components";
import {
  ArchiveRegular,
  ArrowLeftRegular,
  ArrowRightRegular,
  ArrowSyncRegular,
  CodeRegular,
  DocumentRegular,
  DocumentTextRegular,
  ImageRegular,
  MusicNote2Regular,
  VideoRegular,
  MoreHorizontalRegular,
  ShareRegular,
} from "@fluentui/react-icons";
import PathPickerField from "../../components/PathPickerField";
import DeleteButton, { DeleteDialog } from "../../components/DeleteButton";
import { call, errorText } from "../../lib/ipc";
import { formatSize } from "../../lib/ominiNet";
import "./compare.css";

const sides = ["left", "right"] as const;
type Side = (typeof sides)[number];
const labels = { left: "左侧", right: "右侧" };
const filters = { total: "全部", added: "新增", missing: "缺失", different: "有差异", same: "相同" };
type Filter = keyof typeof filters;
const colors = { added: "success", missing: "danger", different: "warning", same: "subtle" } as const;
const icons = {
  code: CodeRegular,
  image: ImageRegular,
  archive: ArchiveRegular,
  document: DocumentTextRegular,
  audio: MusicNote2Regular,
  video: VideoRegular,
  other: DocumentRegular,
};
const kinds = {
  code: "代码",
  image: "图片",
  archive: "压缩包",
  document: "文档",
  audio: "音频",
  video: "视频",
  other: "其他",
};
type Meta = { fullPath: string; sizeBytes: number; modifiedMs: number; createdMs: number | null };
type Entry = Record<Side, Meta | null> & {
  relPath: string;
  fileName: string;
  fileType: keyof typeof icons;
  extension: string;
  status: Exclude<Filter, "total">;
};
type Result = { entries: Entry[]; summary: Record<Filter, number> };
type Checks = Record<Side, { md5: string; sha256: string } | null> & { matched: boolean | null };
const date = (time: number | null) =>
  time === null ? "—" : new Date(time).toLocaleString("zh-CN", { hour12: false });
const pageSize = 50;

const useCompareView = createViewCache({
  dirs: { left: "", right: "" },
  result: undefined as (Result & { addedSide: Side }) | undefined,
  filter: "total" as Filter,
  page: 0,
  busy: false,
  error: "",
  notice: "",
});

export default function FileComparePanel({ addedSide }: { addedSide: Side }) {
  const [{ dirs, result, filter, page, busy, error, notice }, update] = useCompareView();
  const [checks, setChecks] = useState<Checks & { name: string }>();
  const [migration, setMigration] = useState<{ srcPath: string; dstDir: string; relPath: string }>();
  const ready = !!(dirs.left.trim() && dirs.right.trim());
  const entries = filter === "total" ? result?.entries : result?.entries.filter((e) => e.status === filter);
  async function run(job: () => Promise<unknown>) {
    update({ busy: true, error: "", notice: "" });
    try {
      await job();
    } catch (e) {
      update({ error: errorText(e) });
    } finally {
      update({ busy: false });
    }
  }
  async function compare() {
    update({ result: undefined, page: 0 });
    const result = await call<Result>("compare_directories", {
      leftDir: dirs.left, rightDir: dirs.right, addedSide,
    });
    update({ result: { ...result, addedSide } });
  }
  function file(entry: Entry, side: Side) {
    const meta = entry[side];
    if (!meta)
      return (
        <div key={side} className="compare-cell">
          <Caption1>此侧无文件</Caption1>
        </div>
      );
    const Icon = icons[entry.fileType] ?? DocumentRegular;
    const other = side === "left" ? "right" : "left";
    const open = (cmd: string) => run(() => call(cmd, { path: meta.fullPath }));
    return (
      <div key={side} className="compare-cell">
        <div className="compare-row">
          <Icon fontSize={20} color={tokens.colorBrandForeground1} />
          <Text
            weight="semibold"
            truncate
            wrap={false}
            style={{ flex: 1, minWidth: 0 }}
            title={meta.fullPath}
          >
            {entry.fileName}
          </Text>
          <Badge color={colors[entry.status]}>{filters[entry.status]}</Badge>
          <Menu>
            <MenuTrigger disableButtonEnhancement>
              <Button
                disabled={busy}
                appearance="subtle"
                size="small"
                aria-label={labels[side] + entry.relPath + " 操作"}
                icon={<MoreHorizontalRegular />}
              />
            </MenuTrigger>
            <MenuPopover>
              <MenuList>
                <MenuItem onClick={() => open("reveal_in_file_manager")}>
                  在访达 / 文件资源管理器中显示
                </MenuItem>
                <MenuItem onClick={() => open("open_with_default_app")}>使用默认方式打开</MenuItem>
                <MenuItem onClick={() => open("open_omini_editor_window")}>编辑</MenuItem>
                <MenuItem
                  onClick={() =>
                    run(async () =>
                      setChecks({
                        name: entry.relPath,
                        ...(await call<Checks>("compare_file_checksums", {
                          leftPath: entry.left?.fullPath ?? null,
                          rightPath: entry.right?.fullPath ?? null,
                        })),
                      }),
                    )
                  }
                >
                  校验 (MD5 / SHA-256)
                </MenuItem>
                {!entry[other] && (
                  <MenuItem
                    onClick={() =>
                      setMigration({ srcPath: meta.fullPath, dstDir: dirs[other], relPath: entry.relPath })
                    }
                  >
                    迁移到另一侧
                  </MenuItem>
                )}
              </MenuList>
            </MenuPopover>
          </Menu>
        </div>
        {entry.relPath !== entry.fileName && <Caption1>{entry.relPath}</Caption1>}
        <Caption1>
          修改日期 {date(meta.modifiedMs)}　添加日期 {date(meta.createdMs)}
        </Caption1>
        <Caption1>
          大小 {formatSize(meta.sizeBytes)}　类型 {kinds[entry.fileType]} {entry.extension.toUpperCase()}
        </Caption1>
      </div>
    );
  }
  return (
    <div style={{ display: "grid", gap: 14, gridTemplateColumns: "minmax(0,1fr)" }}>
      <div className="compare-top">
        {sides.map((side) => {
          const srcDir = dirs[side],
            dstDir = dirs[side === "left" ? "right" : "left"];
          const disabled = busy || !srcDir.trim();
          return (
            <div key={side}>
              <PathPickerField
                mode="folder"
                label={labels[side] + "目录"}
                disabled={busy}
                value={srcDir}
                onChange={(v) => {
                  update({
                    dirs: { ...dirs, [side]: v },
                    result: undefined,
                    notice: "",
                    error: "",
                    filter: "total",
                    page: 0,
                  });
                }}
              />
              <div className="compare-row" style={{ marginTop: 10, flexWrap: "wrap" }}>
                <Button
                  size="small"
                  icon={<ArchiveRegular />}
                  disabled={disabled}
                  onClick={() =>
                    run(async () => {
                      const output = srcDir.replace(/[\\/]+$/, "") + "-" + Date.now() + ".tar.gz";
                      const path = await call<string>("pack_paths", {
                        paths: [srcDir],
                        output,
                        mode: "tar.gz",
                        compressionLevel: 6,
                      });
                      update({ notice: "已打包至 " + path });
                    })
                  }
                >
                  快速打包
                </Button>
                <DeleteButton
                  size="small"
                  disabled={busy || !ready}
                  icon={side === "left" ? <ArrowRightRegular /> : <ArrowLeftRegular />}
                  message={`将从「${srcDir}」同步到「${dstDir}」，覆盖大小或修改日期不同的同名文件，保留目标目录独有的文件。确定继续吗？`}
                  onConfirm={() =>
                    run(async () => {
                      const r = await call<{ copiedCount: number; skippedCount: number }>(
                        "compare_sync_directories",
                        { srcDir, dstDir },
                      );
                      update({ notice: `同步完成，已复制 ${r.copiedCount} 个文件，跳过 ${r.skippedCount} 个文件。` });
                      await compare();
                    })
                  }
                >
                  快速同步
                </DeleteButton>
                <Button
                  size="small"
                  disabled={disabled}
                  icon={<ShareRegular />}
                  onClick={() => run(() => call("compare_pack_and_share_lan", { dirPath: srcDir }))}
                >
                  打包并在局域网发布
                </Button>
              </div>
            </div>
          );
        })}
        <Button
          appearance="primary"
          icon={<ArrowSyncRegular />}
          disabled={!ready || busy}
          onClick={() => run(compare)}
        >
          {busy ? "处理中…" : "重新对比"}
        </Button>
      </div>
      {notice && (
        <MessageBar intent="success">
          <span data-selectable="true">{notice}</span>
        </MessageBar>
      )}
      {error && <MessageBar intent="error">{error}</MessageBar>}
      <div className="compare-row" style={{ flexWrap: "wrap" }}>
        {(Object.keys(filters) as Filter[]).map((k) => (
          <ToggleButton
            key={k}
            shape="circular"
            checked={filter === k}
            onClick={() => {
              update({ filter: k, page: 0 });
            }}
          >
            {filters[k]} {result?.summary[k] ?? 0}
          </ToggleButton>
        ))}
        <Caption1>按大小和修改日期对比，{labels[result?.addedSide ?? addedSide]}独有的文件标为新增。</Caption1>
      </div>
      <div style={{ maxHeight: "55vh", overflow: "auto" }}>
        {entries?.slice(page * pageSize, (page + 1) * pageSize).map((entry) => (
          <div className="compare-pair" key={entry.relPath}>
            {sides.map((side) => file(entry, side))}
          </div>
        ))}
        {!entries?.length && (
          <div style={{ padding: 32, textAlign: "center" }}>
            {busy ? "处理中…" : result ? "没有符合条件的文件" : "选择左右目录后，点击「重新对比」。"}
          </div>
        )}
      </div>
      {entries && entries.length > pageSize && (
        <div className="compare-row">
          <Button disabled={!page} onClick={() => update({ page: page - 1 })}>
            上一页
          </Button>
          {page + 1} / {Math.ceil(entries.length / pageSize)}
          <Button disabled={(page + 1) * pageSize >= entries.length} onClick={() => update({ page: page + 1 })}>
            下一页
          </Button>
        </div>
      )}
      {migration && (
        <DeleteDialog
          message={`将「${migration.relPath}」复制到「${migration.dstDir}」，保留源文件。如果目标文件已出现，将覆盖它。确定迁移吗？`}
          close={() => setMigration(undefined)}
          onConfirm={() =>
            run(async () => {
              await call("compare_migrate_file", migration);
              await compare();
            })
          }
        />
      )}
      {checks && (
        <Dialog
          open
          onOpenChange={(_, d) => {
            if (!d.open) setChecks(undefined);
          }}
        >
          <DialogSurface>
            <DialogBody>
              <DialogTitle>文件校验</DialogTitle>
              <DialogContent style={{ overflowWrap: "anywhere" }}>
                {checks.name}{" "}
                {checks.matched != null && (
                  <Badge color={checks.matched ? "success" : "danger"}>
                    {checks.matched ? "一致" : "不一致"}
                  </Badge>
                )}
                {sides.map((s) => (
                  <p key={s}>
                    {labels[s]}
                    <br />
                    {checks[s] ? (
                      <code>
                        MD5　{checks[s].md5}
                        <br />
                        SHA-256　{checks[s].sha256}
                      </code>
                    ) : (
                      "无文件"
                    )}
                  </p>
                ))}
              </DialogContent>
              <DialogActions>
                <Button onClick={() => setChecks(undefined)}>关闭</Button>
              </DialogActions>
            </DialogBody>
          </DialogSurface>
        </Dialog>
      )}
    </div>
  );
}
