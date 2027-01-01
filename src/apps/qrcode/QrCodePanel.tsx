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
import { useEffect, useRef, useState } from "react";
import {
  Button, Caption1, Field, Input, Dropdown, Option, Slider, Subtitle1, Switch, Tab, TabList,
  Text, Textarea, makeStyles, tokens,
} from "@fluentui/react-components";
import { ArrowDownload20Regular, Image20Regular, QrCode24Regular } from "@fluentui/react-icons";
import { call, isTauri } from "../../lib/ipc";

const useStyles = makeStyles({
  studio: {
    display: "grid", gridTemplateColumns: "minmax(0, 3fr) minmax(280px, 2fr)",
    gap: "clamp(16px, 3vw, 36px)", alignItems: "start",
    "@media (max-width: 760px)": { gridTemplateColumns: "minmax(0, 1fr)" },
  },
  controls: { display: "grid", gridTemplateColumns: "minmax(0, 1fr)", gap: "16px" },
  grid: {
    display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(min(164px, 100%), 1fr))",
    gap: "12px", alignItems: "end",
    "& > *": { minWidth: 0 }, "& .fui-Input": { minWidth: 0, maxWidth: "100%" },
  },
  preview: {
    position: "sticky", top: "64px", display: "flex", flexDirection: "column",
    alignItems: "center", gap: "16px", padding: "20px 12px",
    backgroundColor: tokens.colorNeutralBackground2, borderRadius: tokens.borderRadiusLarge,
    "@media (max-width: 760px)": { position: "static" },
  },
  frame: {
    width: "min(100%, 320px)", aspectRatio: "1", display: "grid", placeItems: "center",
    textAlign: "center", backgroundColor: tokens.colorNeutralBackground1,
    boxShadow: tokens.shadow4, color: tokens.colorNeutralForeground3,
  },
  actions: { display: "flex", flexWrap: "wrap", gap: "8px", justifyContent: "center" },
});

const choices = {
  wifiEncryption: { WPA: "WPA/WPA2", WEP: "WEP", nopass: "无密码" },
  fgMode: { solid: "纯色", gradient: "自上而下渐变", image: "图片蒙版" },
  dotShape: { square: "方形", rounded: "圆角", dot: "圆点", diamond: "菱形" },
  eyeShape: { square: "方形", rounded: "圆角", circle: "圆形" },
  ecLevel: { L: "L (7%)", M: "M (15%)", Q: "Q (25%)", H: "H (30%)" },
};

type Design = { [K in keyof typeof choices]: keyof typeof choices[K] } & {
  contentType: "text" | "url" | "wifi";
  text: string;
  url: string;
  wifiSsid: string;
  wifiPassword: string;
  wifiHidden: boolean;
  size: number;
  margin: number;
  transparent: boolean;
  follow: boolean;
  maskImage: string;
  fgColor: string;
  gradientStart: string;
  gradientEnd: string;
  bgColor: string;
  eyeColor: string;
};

const initial: Design = {
  contentType: "text", text: "", url: "", wifiSsid: "", wifiPassword: "",
  wifiEncryption: "WPA", wifiHidden: false, size: 320, margin: 4, ecLevel: "M",
  transparent: false, follow: true, fgMode: "solid", maskImage: "",
  fgColor: "#0b1020", gradientStart: "#0f6cbd", gradientEnd: "#302055",
  bgColor: "#ffffff", eyeColor: "#0b1020", dotShape: "square", eyeShape: "square",
};

function optionsFor(d: Design) {
  const { transparent, follow, url, text, wifiPassword, wifiSsid, wifiEncryption,
    wifiHidden, maskImage, ...visual } = d;
  return {
    ...visual,
    ...(d.contentType === "wifi" ? {
      wifiSsid, wifiEncryption, wifiHidden,
      wifiPassword: wifiEncryption === "nopass" ? undefined : wifiPassword,
    } : { text: d.contentType === "url" ? url.trim() : text }),
    maskImage: d.fgMode === "image" ? maskImage : undefined,
    bgColor: transparent ? "transparent" : d.bgColor,
    eyeColor: follow ? undefined : d.eyeColor,
  };
}

function download(blob: Blob, extension: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(blob);
  link.download = `二维码.${extension}`;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(link.href), 30000);
}

async function exportPng(src: string, size: number) {
  const image = new Image();
  image.src = src;
  await image.decode();
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = size;
  const context = canvas.getContext("2d");
  if (!context) throw new Error();
  context.drawImage(image, 0, 0, size, size);
  const png = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, "image/png"));
  if (!png) throw new Error();
  download(png, "png");
}

const hex = /^#[0-9a-f]{6}$/i;

export default function QrCodePanel() {
  const styles = useStyles();
  const [d, setDesign] = useState(initial);
  const [result, setResult] = useState<{ design: Design; blob: Blob; src: string }>();
  const [error, setError] = useState("");
  const [fileError, setFileError] = useState("");
  const picker = useRef<HTMLInputElement>(null);
  const reader = useRef<FileReader | null>(null);
  const preview = result?.design === d ? result : undefined;
  const wifi = d.contentType === "wifi";
  const empty = !(wifi ? d.wifiSsid : d.contentType === "url" ? d.url : d.text).trim();
  const missingImage = d.fgMode === "image" && !d.maskImage;
  const invalid = ![d.fgColor, d.gradientStart, d.gradientEnd, d.bgColor, d.eyeColor].every(c => hex.test(c));
  const hint = !isTauri() ? "请在桌面版中生成二维码" :
    empty ? (wifi ? "请输入网络名称" : "输入内容后即可预览") :
    missingImage ? "请选择蒙版图片" : invalid ? "请检查颜色值" : "";

  function update(change: Partial<Design>) {
    setError("");
    setDesign(previous => ({ ...previous, ...change }));
  }

  useEffect(() => {
    if (hint) return;
    let active = true;
    let src = "";
    const timer = window.setTimeout(async () => {
      try {
        const svg = await call<string>("qrcode_generate", { options: optionsFor(d) });
        if (!active) return;
        const blob = new Blob([svg], { type: "image/svg+xml;charset=utf-8" });
        src = URL.createObjectURL(blob);
        setResult({ design: d, blob, src });
      } catch {
        if (active) setError("生成失败，请检查输入内容或缩短文本。");
      }
    }, 250);
    return () => {
      active = false;
      clearTimeout(timer);
      if (src) URL.revokeObjectURL(src);
    };
  }, [d, hint]);

  function readImage(file: File) {
    reader.current?.abort();
    const next = new FileReader();
    reader.current = next;
    update({ maskImage: "" });
    setFileError("");
    next.onerror = () => setFileError("图片读取失败，请重新选择。");
    next.onload = () => update({ maskImage: String(next.result) });
    next.readAsDataURL(file);
  }

  function select(key: keyof typeof choices, label: string) {
    return (
      <Field label={label}>
        <Dropdown style={{ minWidth: 0 }} selectedOptions={[d[key]]} value={Object.entries(choices[key]).find(([v]) => v === d[key])?.[1]} onOptionSelect={(_, data) => update({ [key]: data.optionValue })}>
          {Object.entries(choices[key]).map(([value, title]) => <Option key={value} value={value}>{title}</Option>)}
        </Dropdown>
      </Field>
    );
  }

  function color(key: "fgColor" | "gradientStart" | "gradientEnd" | "bgColor" | "eyeColor", label: string) {
    const valid = hex.test(d[key]);
    return (
      <Field label={label} validationMessage={valid ? undefined : "请输入六位色值，如 #112233"}>
        <Input value={d[key]} maxLength={7} onChange={(_, data) => update({ [key]: data.value })}
          onBlur={() => { if (!valid) update({ [key]: initial[key] }); }}
          contentBefore={
            <input type="color" aria-label={`选择${label}`} value={valid ? d[key] : initial[key]}
              style={{ width: 30, height: 24, border: 0, padding: 0, cursor: "pointer" }}
              onChange={event => update({ [key]: event.target.value })} />
          } />
      </Field>
    );
  }

  return (
    <div className={styles.studio}>
      <div className={styles.controls}>
        <TabList selectedValue={d.contentType} onTabSelect={(_, data) => update({ contentType: data.value as Design["contentType"] })}>
          <Tab value="text">文本</Tab><Tab value="url">网址</Tab><Tab value="wifi">WiFi</Tab>
        </TabList>
        {wifi ? (
          <>
            <Field label="网络名称（SSID）">
              <Input value={d.wifiSsid} onChange={(_, data) => update({ wifiSsid: data.value })} />
            </Field>
            <div className={styles.grid}>
              {select("wifiEncryption", "加密方式")}
              {d.wifiEncryption !== "nopass" && (
                <Field label="密码">
                  <Input type="password" autoComplete="off" value={d.wifiPassword}
                    onChange={(_, data) => update({ wifiPassword: data.value })} />
                </Field>
              )}
            </div>
            <Switch label="隐藏网络" checked={d.wifiHidden} onChange={(_, data) => update({ wifiHidden: data.checked })} />
          </>
        ) : d.contentType === "url" ? (
          <Field label="网址">
            <Input type="url" placeholder="https://example.com" value={d.url} onChange={(_, data) => update({ url: data.value })} />
          </Field>
        ) : (
          <Field label="文本内容">
            <Textarea rows={3} resize="vertical" placeholder="输入要分享的内容" value={d.text}
              onChange={(_, data) => update({ text: data.value })} />
          </Field>
        )}
        <Subtitle1>颜色与样式</Subtitle1>
        <div className={styles.grid}>
          {select("fgMode", "码颜色")}
          {d.fgMode === "solid" && color("fgColor", "前景色")}
          {d.fgMode === "image" && (
            <>
              <input hidden ref={picker} type="file" accept="image/png,image/jpeg,image/webp"
                onChange={event => {
                  const file = event.target.files?.[0];
                  if (file) readImage(file);
                  event.target.value = "";
                }} />
              <Button icon={<Image20Regular />} onClick={() => picker.current?.click()}>
                {d.maskImage ? "更换图片" : "选择图片"}
              </Button>
              {fileError && <Text role="alert">{fileError}</Text>}
            </>
          )}
        </div>
        {d.fgMode === "gradient" && <div className={styles.grid}>
          {color("gradientStart", "起始色")}{color("gradientEnd", "终止色")}
        </div>}
        <div className={styles.grid}>
          {!d.transparent && color("bgColor", "码背景")}
          <Switch label="透明背景" checked={d.transparent} onChange={(_, data) => update({ transparent: data.checked })} />
        </div>
        <div className={styles.grid}>
          {select("dotShape", "码点形状")}{select("eyeShape", "码眼形状")}
        </div>
        <div className={styles.grid}>
          <Field label="码眼颜色">
            <Switch label="跟随码颜色" checked={d.follow} onChange={(_, data) => update({ follow: data.checked })} />
          </Field>
          {!d.follow && color("eyeColor", "自定义码眼颜色")}
        </div>
        <Field label={`外部边距（${d.margin}）`}>
          <Slider min={0} max={10} step={1} value={d.margin} onChange={(_, data) => update({ margin: data.value })} />
        </Field>
        <div className={styles.grid}>
          {select("ecLevel", "容错率")}
          <Field label="尺寸（像素）">
            <Dropdown style={{ minWidth: 0 }} selectedOptions={[String(d.size)]} value={String(d.size)} onOptionSelect={(_, data) => update({ size: Number(data.optionValue) })}>
              {[256, 320, 512, 1024].map(size => <Option key={size}>{String(size)}</Option>)}
            </Dropdown>
          </Field>
        </div>
      </div>
      <aside className={styles.preview}>
        <Subtitle1>实时预览</Subtitle1>
        <div className={styles.frame}>
          {preview ? <img src={preview.src} alt="二维码预览" width="100%" /> :
            <div role="status"><QrCode24Regular /><br />{hint || (error ? "暂无预览" : "正在生成…")}</div>}
        </div>
        {error && <Text role="alert" style={{ color: tokens.colorStatusDangerForeground1 }}>{error}</Text>}
        <Caption1>{d.size} × {d.size} 像素 · {d.transparent ? "透明背景" : "不透明背景"}</Caption1>
        <div className={styles.actions}>
          <Button icon={<ArrowDownload20Regular />} disabled={!preview}
            onClick={() => preview && download(preview.blob, "svg")}>下载 SVG</Button>
          <Button appearance="primary" icon={<ArrowDownload20Regular />} disabled={!preview}
            onClick={() => preview && void exportPng(preview.src, d.size).catch(() => setError("导出失败，请重试。"))}>下载 PNG</Button>
        </div>
        <Caption1>{wifi ? "二维码包含网络信息，请谨慎分享。" : "建议在分享前扫码测试。"}</Caption1>
      </aside>
    </div>
  );
}
