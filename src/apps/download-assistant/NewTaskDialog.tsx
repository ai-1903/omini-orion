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
  Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle,
  Field, Input, MessageBar, MessageBarBody, Textarea, makeStyles,
} from "@fluentui/react-components";
import DropZone from "../../components/DropZone";
import PathPickerField from "../../components/PathPickerField";
import { downloader, type DownloadSettings } from "../../lib/downloader";
import { errorText } from "../../lib/ipc";

const useStyles = makeStyles({
  fields: { display: "grid", gap: "14px", padding: "2px", gridTemplateColumns: "minmax(0, 1fr)" },
  summary: { cursor: "pointer", fontWeight: 600, paddingBlock: "6px" },
});

const lines = (text: string) => text.split("\n").map(line => line.trim()).filter(Boolean);

interface Props {
  kind: "link" | "torrent";
  settings: DownloadSettings;
  defaultDir: string;
  running: boolean;
  onClose: () => void;
  onAdded: () => void;
}

export default function NewTaskDialog({ kind, settings, defaultDir, running, onClose, onAdded }: Props) {
  const styles = useStyles();
  const [dir, setDir] = useState(settings.defaultDir || defaultDir);
  const [paths, setPaths] = useState<string[]>([]);
  const [links, setLinks] = useState("");
  const [out, setOut] = useState("");
  const [agent, setAgent] = useState(settings.userAgent);
  const [headers, setHeaders] = useState("");
  const [split, setSplit] = useState(String(settings.split));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const urls = lines(links);
  const torrent = kind === "torrent";
  const invalid = torrent
    ? paths.length && !paths[0].toLowerCase().endsWith(".torrent") ? "请选择 .torrent 文件。" : ""
    : urls.some(url => !/^(https?:\/\/[^\s]+|magnet:\?[^\s]+)$/i.test(url)) ? "每行请输入一个 HTTP、HTTPS 或磁力链接。"
    : urls.length === 1 && /[\\/]/.test(out) ? "文件名不能包含路径分隔符。"
    : !Number.isInteger(+split) || +split < 1 || +split > 64 ? "分片数须为 1 到 64 之间的整数。"
    : lines(headers).some(line => !/^[^:\s]+:/.test(line)) ? "请按“名称: 值”的格式填写请求头。" : "";

  async function submit() {
    setBusy(true);
    setError("");
    let added = 0;
    try {
      if (!running) await downloader.start();
      const folder = dir.trim() || undefined;
      if (torrent) {
        await downloader.addTorrent(paths[0], folder);
      } else {
        for (const url of urls) {
          await downloader.addLink({
            uris: [url], dir: folder, out: urls.length === 1 ? out.trim() || undefined : undefined,
            headers: lines(headers), userAgent: agent.trim() || undefined, split: +split,
          });
          added++;
        }
      }
      onAdded();
    } catch (reason) {
      if (added) setLinks(urls.slice(added).join("\n"));
      setError((added ? `已添加 ${added} 个任务，其余链接已保留。` : "") + "添加失败，请检查引擎和任务参数。" + errorText(reason));
      setBusy(false);
    }
  }

  return (
    <Dialog open onOpenChange={(_, d) => { if (!busy && !d.open) onClose(); }}>
      <DialogSurface>
        <DialogBody>
          <DialogTitle>{torrent ? "种子任务（.torrent）" : "链接任务（HTTP / 磁力）"}</DialogTitle>
          <DialogContent>
            <div className={styles.fields} inert={busy}>
              {torrent ? (
                <DropZone mode="file" accept=".torrent" label="选择 .torrent 种子文件" paths={paths} onChange={setPaths} />
              ) : (
                <>
                  <Field label="下载链接" hint="每行一个链接，每个链接创建一个任务。">
                    <Textarea rows={4} resize="vertical" value={links} placeholder="粘贴 HTTP、HTTPS 或磁力链接"
                      onChange={(_, d) => { setLinks(d.value); if (lines(d.value).length > 1) setOut(""); }} />
                  </Field>
                  <Field label="自定义文件名" hint={urls.length > 1 ? "仅添加单个链接时可用" : undefined}>
                    <Input disabled={urls.length > 1} placeholder="留空使用原文件名" value={out} onChange={(_, d) => setOut(d.value)} />
                  </Field>
                </>
              )}
              {settings.askDirEachTime && (
                <MessageBar intent="warning"><MessageBarBody>每次询问已开启，请确认保存位置</MessageBarBody></MessageBar>
              )}
              <PathPickerField mode="folder" label="保存目录" value={dir} onChange={setDir} placeholder="使用默认下载目录" />
              {!torrent && (
                <details>
                  <summary className={styles.summary}>高级选项</summary>
                  <div className={styles.fields}>
                    <Field label="自定义 User-Agent">
                      <Input value={agent} placeholder="留空使用默认" onChange={(_, d) => setAgent(d.value)} />
                    </Field>
                    <Field label="自定义请求头（Header）" hint="每行一条，格式为“名称: 值”。">
                      <Textarea value={headers} onChange={(_, d) => setHeaders(d.value)} />
                    </Field>
                    <Field label="分片数">
                      <Input type="number" min={1} max={64} value={split} onChange={(_, d) => setSplit(d.value)} />
                    </Field>
                  </div>
                </details>
              )}
              {(invalid || error) && <MessageBar intent="error"><MessageBarBody>{invalid || error}</MessageBarBody></MessageBar>}
            </div>
          </DialogContent>
          <DialogActions>
            <Button disabled={busy} onClick={onClose}>取消</Button>
            <Button appearance="primary" disabled={busy || !!invalid || !(torrent ? paths.length : urls.length)}
              onClick={submit}>{busy ? "正在添加…" : running ? "添加任务" : "启动引擎并添加"}</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
