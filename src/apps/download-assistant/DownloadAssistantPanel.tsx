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
import DeleteButton, { DeleteDialog } from "../../components/DeleteButton";
import { useEffect, useState } from "react";
import {
  Badge, Button, Caption1, Card, Menu, MenuDivider, MenuItem, MenuList, MenuPopover,
  MenuTrigger, MessageBar, MessageBarActions, MessageBarBody, ProgressBar, SplitButton,
  Subtitle1, Tab, TabList, Text, makeStyles, tokens,
} from "@fluentui/react-components";
import {
  Add20Regular, ArrowDownload24Regular, Delete20Regular, Pause20Regular, Play20Regular,
} from "@fluentui/react-icons";
import { StaggerItem } from "../../components/Motion";
import { downloader, type DownloadSettings, type DownloadStatus, type DownloadTask } from "../../lib/downloader";
import { isTauri, errorText } from "../../lib/ipc";
import { formatSize, formatSpeed } from "../../lib/ominiNet";
import NewTaskDialog from "./NewTaskDialog";

const useStyles = makeStyles({
  stack: { display: "flex", flexDirection: "column", gap: "12px", minWidth: 0 },
  row: { display: "flex", alignItems: "center", flexWrap: "wrap", gap: "10px" },
  tabs: { flexWrap: "wrap", "& button": { paddingInline: "8px" } },
  end: { marginLeft: "auto" },
  task: { padding: "16px", gap: "12px", overflowWrap: "anywhere" },
  name: { flex: "1 1 180px", minWidth: 0 },
  progress: { flexGrow: 1, minWidth: "80px" },
  empty: {
    display: "flex", flexDirection: "column", alignItems: "center", gap: "10px",
    padding: "56px 12px", color: tokens.colorNeutralForeground2, textAlign: "center",
  },
  metrics: { fontVariantNumeric: "tabular-nums", color: tokens.colorNeutralForeground2 },
  danger: { color: tokens.colorStatusDangerForeground1 },
});

const states = {
  active: ["下载中", "brand"], waiting: ["等待中", "informative"], paused: ["已暂停", "warning"],
  complete: ["已完成", "success"], error: ["出错", "danger"], removed: ["已移除", "subtle"],
} as const;
const filters = ["all", "active", "waiting", "complete"] as const;

function remaining(task: DownloadTask) {
  if (!task.downloadSpeed || !task.totalLength) return "剩余时间未知";
  const seconds = Math.max(0, Math.ceil((task.totalLength - task.completedLength) / task.downloadSpeed));
  if (seconds >= 3600) return `预计剩余 ${Math.floor(seconds / 3600)} 小时 ${Math.floor(seconds / 60) % 60} 分钟`;
  if (seconds >= 60) return `预计剩余 ${Math.floor(seconds / 60)} 分 ${seconds % 60} 秒`;
  return `预计剩余 ${seconds} 秒`;
}

type Action = () => Promise<unknown>;

function TaskRow({ task, busy, run }: { task: DownloadTask; busy: boolean; run: (action: Action) => void }) {
  const styles = useStyles();
  const [label, color] = states[task.status];
  return (
    <Card appearance="outline" className={styles.task}>
      <div className={styles.row}>
        <Badge appearance="tint" color={color}>{label}</Badge>
        <Text className={styles.name} weight="semibold" title={task.dir}>{task.name || "未命名任务"}</Text>
        <div className={styles.row}>
          {(task.status === "active" || task.status === "waiting") && (
            <Button size="small" disabled={busy} icon={<Pause20Regular />} onClick={() => run(() => downloader.pause(task.gid))}>暂停</Button>
          )}
          {task.status === "paused" && (
            <Button size="small" disabled={busy} icon={<Play20Regular />} onClick={() => run(() => downloader.resume(task.gid))}>继续</Button>
          )}
          <DeleteButton size="small" disabled={busy} message={`确定移除下载任务「${task.name || task.gid}」吗？`} icon={<Delete20Regular />}
            onConfirm={() => run(() => downloader.remove(task.gid))}>移除</DeleteButton>
        </div>
      </div>
      <div className={styles.row}>
        <ProgressBar className={styles.progress} aria-label="下载进度" value={task.percent / 100}
          color={task.status === "complete" ? "success" : task.status === "error" ? "error" : "brand"} />
        <Text className={styles.metrics}>{task.percent.toFixed(1)}%</Text>
      </div>
      <div className={styles.row}>
        <Caption1 className={styles.metrics}>{formatSize(task.completedLength)} / {task.totalLength ? formatSize(task.totalLength) : "大小未知"}</Caption1>
        <Caption1>↓ {formatSpeed(task.downloadSpeed)}</Caption1>
        {task.status === "active" && <Caption1>{remaining(task)}</Caption1>}
      </div>
      {task.errorMessage && <Text className={styles.danger}>错误详情：{task.errorMessage}</Text>}
    </Card>
  );
}

interface Props {
  settings: DownloadSettings;
  onSettings: () => void;
}

export default function DownloadAssistantPanel({ settings, onSettings }: Props) {
  const styles = useStyles();
  const [status, setStatus] = useState<DownloadStatus>();
  const [filter, setFilter] = useState("all");
  const [dialog, setDialog] = useState<"link" | "torrent">();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [offline, setOffline] = useState(false);
  const [revision, refresh] = useState(0);
  const desktop = isTauri();

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    let pending = false;
    async function poll() {
      if (pending) return;
      pending = true;
      try {
        const next = await downloader.status();
        if (active) {
          setStatus(next);
          setOffline(false);
        }
      } catch {
        if (active) setOffline(true);
      } finally {
        pending = false;
      }
    }
    void poll();
    const timer = window.setInterval(poll, 1200);
    return () => { active = false; window.clearInterval(timer); };
  }, [desktop, revision]);

  async function run(action: Action) {
    setBusy(true);
    setError("");
    try {
      await action();
    } catch (reason) {
      setError("操作失败，请检查下载引擎。" + errorText(reason));
    } finally {
      setBusy(false);
      refresh(n => n + 1);
    }
  }

  const tasks = status?.tasks ?? [];
  const select = (key: string) => key === "all" ? tasks : tasks.filter(task => task.status === key);
  const visible = select(filter);
  const completed = select("complete");
  const running = !!status?.running;
  const missing = desktop && status && !status.engineAvailable;
  const disabled = busy || !status?.engineAvailable || offline;
  const openLink = () => setDialog("link");

  const [clearing, setClearing] = useState(false);
  async function clearCompleted() {
    // aria2 purges failed and removed results too. Preserve those when present.
    if (status?.numStopped === completed.length && !tasks.some(t => t.status === "error" || t.status === "removed")) {
      await downloader.purge();
    } else {
      for (const task of completed) await downloader.remove(task.gid);
    }
  }

  return (
    <div className={styles.stack}>
      {clearing && <DeleteDialog message={`确定清理全部 ${completed.length} 条已完成记录吗？`}
        disabled={busy || !running || !completed.length} close={() => setClearing(false)}
        onConfirm={() => run(clearCompleted)} />}
      <div className={styles.row}>
        <TabList className={styles.tabs} selectedValue={filter} onTabSelect={(_, d) => setFilter(String(d.value))}>
          {filters.map(key => (
            <Tab key={key} value={key}>{key === "all" ? "全部" : states[key][0]}（{select(key).length}）</Tab>
          ))}
        </TabList>
        <Badge appearance="tint" size="large">↓ {formatSpeed(status?.downloadSpeed ?? 0)}　↑ {formatSpeed(status?.uploadSpeed ?? 0)}</Badge>
        <Badge appearance="tint" color={missing || offline ? "warning" : running ? "success" : "informative"}>
          {offline ? "引擎状态未知" : missing ? "未检测到 aria2c" : running ? "aria2 运行中" : desktop && !status ? "正在检测引擎…" : "引擎未启动"}
        </Badge>
        <div className={styles.end}>
          <Menu positioning="below-end">
            <MenuTrigger disableButtonEnhancement>
              {trigger => (
                <SplitButton appearance="primary" disabled={disabled} icon={<Add20Regular />}
                  primaryActionButton={{ onClick: openLink }}
                  menuButton={{ ...trigger, "aria-label": "更多下载操作" }}>新建任务</SplitButton>
              )}
            </MenuTrigger>
            <MenuPopover>
              <MenuList>
                <MenuItem onClick={openLink}>链接任务（HTTP / 磁力）</MenuItem>
                <MenuItem onClick={() => setDialog("torrent")}>种子任务（.torrent）</MenuItem>
                <MenuDivider />
                <MenuItem disabled={!running} onClick={() => run(downloader.pauseAll)}>全部暂停</MenuItem>
                <MenuItem disabled={!running} onClick={() => run(downloader.resumeAll)}>全部继续</MenuItem>
                <MenuItem className={styles.danger} disabled={busy || !running || !completed.length} onClick={() => setClearing(true)}>清理已完成记录</MenuItem>
                <MenuItem onClick={() => run(running ? downloader.stop : downloader.start)}>{running ? "停止引擎" : "启动引擎"}</MenuItem>
              </MenuList>
            </MenuPopover>
          </Menu>
        </div>
      </div>
      {missing && (
        <MessageBar intent="warning" layout="multiline">
          <MessageBarBody>未检测到 aria2c 下载引擎。可在终端执行 brew install aria2 安装，或在「设置 → 下载助理」中指定 aria2c 路径。</MessageBarBody>
          <MessageBarActions><Button onClick={onSettings}>前往下载助理设置</Button></MessageBarActions>
        </MessageBar>
      )}
      {offline && <MessageBar intent="warning"><MessageBarBody>无法读取下载状态，正在重试…</MessageBarBody></MessageBar>}
      {error && <MessageBar intent="error"><MessageBarBody>{error}</MessageBarBody>
        <MessageBarActions><Button onClick={() => setError("")}>关闭</Button></MessageBarActions>
      </MessageBar>}
      {visible.map((task, index) => (
        <StaggerItem key={task.gid} delay={Math.min(index, 8) * 35}>
          <div><TaskRow task={task} busy={disabled || !running} run={run} /></div>
        </StaggerItem>
      ))}
      {!visible.length && (
        <div className={styles.empty}>
          <ArrowDownload24Regular />
          <Subtitle1>{tasks.length ? "此分类暂无任务" : "暂无下载任务"}</Subtitle1>
          <Text>{!desktop ? "请在桌面版中管理下载任务。" : tasks.length ? "切换到「全部」查看其他任务。" :
            missing ? "配置下载引擎后即可新建任务。" : "点击「新建任务」添加下载链接或种子文件。"}</Text>
        </div>
      )}
      {dialog && (
        <NewTaskDialog kind={dialog} settings={settings} defaultDir={status?.defaultDir ?? ""} running={running}
          onClose={() => setDialog(undefined)}
          onAdded={() => { setDialog(undefined); setFilter("all"); setError(""); refresh(n => n + 1); }} />
      )}
    </div>
  );
}
