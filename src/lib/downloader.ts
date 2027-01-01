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
import { call } from "./ipc";

export interface DownloadSettings {
  defaultDir: string;
  askDirEachTime: boolean;
  maxConcurrentDownloads: number;
  maxConnectionPerServer: number;
  split: number;
  maxOverallDownloadLimit: string;
  maxOverallUploadLimit: string;
  continueDownload: boolean;
  autoRename: boolean;
  rpcPort: number;
  aria2Path: string;
  userAgent: string;
  proxy: string;
}

export interface DownloadTask {
  gid: string;
  name: string;
  status: "active" | "waiting" | "paused" | "complete" | "error" | "removed";
  totalLength: number;
  completedLength: number;
  downloadSpeed: number;
  uploadSpeed: number;
  connections: number;
  dir: string;
  errorMessage: string | null;
  percent: number;
}

export interface DownloadStatus {
  engineAvailable: boolean;
  running: boolean;
  aria2Path: string | null;
  aria2Version: string | null;
  rpcPort: number;
  defaultDir: string;
  downloadSpeed: number;
  uploadSpeed: number;
  numActive: number;
  numWaiting: number;
  numStopped: number;
  tasks: DownloadTask[];
}

interface LinkOptions {
  uris: string[];
  dir?: string;
  out?: string;
  headers: string[];
  userAgent?: string;
  split: number;
}

export const downloader = {
  status: () => call<DownloadStatus>("download_status"),
  start: () => call<DownloadStatus>("download_start_engine"),
  stop: () => call<void>("download_stop_engine"),
  addLink: (options: LinkOptions) => call<string>("download_add_uri", { ...options }),
  addTorrent: (torrentPath: string, dir?: string) => call<string>("download_add_torrent", { torrentPath, dir }),
  pause: (gid: string) => call<void>("download_pause", { gid }),
  resume: (gid: string) => call<void>("download_resume", { gid }),
  remove: (gid: string) => call<void>("download_remove", { gid }),
  pauseAll: () => call<void>("download_pause_all"),
  resumeAll: () => call<void>("download_resume_all"),
  purge: () => call<void>("download_purge_stopped"),
};
