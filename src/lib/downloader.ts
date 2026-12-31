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
