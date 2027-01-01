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
import { useEffect, useState } from "react";
import {
  Avatar, Badge, Button, Field, Input, Dropdown, Option, Spinner, Tab, TabList, Textarea, Title2, tokens,
} from "@fluentui/react-components";
import { ArrowSync20Regular } from "@fluentui/react-icons";
import { PageEnter } from "../../components/Motion";
import { chatError, chatnetCreateAgent, chatnetCreateInvite, chatnetPairHub, previewDevice, type ChatHubPeer, type ChatInvite } from "../../lib/chatNet";
import { isTauri } from "../../lib/ipc";
import { BRAND } from "../../lib/brand";
import { Copy, Modal, useStyles } from "./shared";

export function Pair({close, hub, peer, port}: {
  close: () => void; hub: boolean; peer?: ChatHubPeer; port:number;
}) {
  const s = useStyles();
  const [entering, setEntering] = useState(!!peer);
  const [ip,setIp] = useState(peer?.ip ?? "");
  const [remotePort,setPort] = useState(String(peer?.port || port || ""));
  const [digits,setDigits] = useState("");
  const [invite,setInvite] = useState<ChatInvite>();
  const [revision, renew] = useState(0);
  const [error,setError] = useState("");
  const [busy,setBusy] = useState(false);
  const [expired,setExpired] = useState(false);
  useEffect(() => {
    if (entering) return;
    let active = true;
    let expiry: number;
    setInvite(undefined);
    setExpired(false);
    setError("");
    const timer = window.setTimeout(async () => {
      try {
        const result = await chatnetCreateInvite(hub ? "hub" : "device");
        if (!active) return;
        setInvite(result);
        expiry = window.setTimeout(() => setExpired(true), Math.max(0,result.expiresAtMs-Date.now()));
      } catch (e) { if (active) setError(chatError(e)); }
    },0);
    return () => { active=false; clearTimeout(timer); clearTimeout(expiry); };
  },[hub,entering,revision]);

  async function pair() {
    setBusy(true);
    setError("");
    try {
      await chatnetPairHub(ip.trim(),Number(remotePort),digits);
      close();
    } catch (e) { setError(chatError(e)); setBusy(false); }
  }

  return <Modal title={hub ? "配对中枢" : "添加设备"} close={close}>
    {hub && <TabList selectedValue={entering ? "enter" : "show"}
      onTabSelect={(_,d) => {setError(""); setEntering(d.value==="enter");}}>
      <Tab disabled={busy} value="show">展示配对码</Tab>
      <Tab disabled={busy} value="enter">输入配对码</Tab>
    </TabList>}
    <PageEnter key={String(entering)}>
      <div style={{display:"grid",gap:16,paddingBlock:16,justifyItems:entering ? "stretch" : "center"}}>
        {entering ? <form className={s.stack} onSubmit={e => {e.preventDefault(); void pair();}}>
          <Field label="对方中枢的 IP 地址" required><Input value={ip} onChange={(_,d) => setIp(d.value)}/></Field>
          <Field label="端口" required><Input type="number" min={1} max={65535} value={remotePort} onChange={(_,d) => setPort(d.value)}/></Field>
          <Field label="对方中枢的 6 位配对码" required>
            <Input input={{inputMode:"numeric"}} value={digits} onChange={(_,d) => setDigits(d.value.replace(/\D/g,"").slice(0,6))}/>
          </Field>
          <Button type="submit" appearance="primary" disabled={busy || !ip.trim() || !remotePort || digits.length!==6}>
            {busy ? "正在配对…" : "连接配对"}
          </Button>
        </form> : <>
          {expired ? <span role="status">邀请码已过期，请刷新。</span> : invite ? <>
            <img width={204} height={204} alt="配对二维码" src={"data:image/svg+xml;charset=utf-8,"+encodeURIComponent(invite.qrSvg)}/>
            <div className={s.row}>
              <Title2 style={{fontFamily:tokens.fontFamilyMonospace,letterSpacing:3}}>{invite.code}</Title2>
              <Copy key={invite.code} label="复制邀请码" value={invite.code}/>
            </div>
            <span>{hub ? `在另一台 ${BRAND.product.name} 上输入本机 IP 地址、端口（${port}）和配对码。` :
              `在 ${BRAND.ominiChatNet.chatProductName} 客户端输入邀请码或扫描二维码。`}</span>
            <span>有效期至 {new Date(invite.expiresAtMs).toLocaleTimeString("zh-CN")}</span>
            {!isTauri() && <Button onClick={async () => {
              if (hub) await chatnetPairHub("192.168.1.53",port,invite.code);
              else previewDevice();
              close();
            }}>{hub ? "模拟其他中枢加入" : "模拟客户端扫码配对"}</Button>}
          </> : !error && <Spinner label="正在生成邀请码…"/>}
          <Button icon={<ArrowSync20Regular/>} onClick={() => renew(n => n+1)}>刷新邀请码</Button>
        </>}
        {error && <span role="alert" className={s.dangerIcon}>{error}</span>}
        {!isTauri() && <Badge color="informative" appearance="tint">仅供预览，无法实际配对</Badge>}
      </div>
    </PageEnter>
  </Modal>;
}

const colors = {blue:"蓝色", teal:"青色", purple:"紫色", cranberry:"莓红色", pumpkin:"橙色"};
type Color = keyof typeof colors;
export function avatarColor(color:string): Color {
  return Object.hasOwn(colors,color) ? color as Color : "blue";
}

export function CreateAgent({close}: {close: () => void}) {
  const [modelName,setModel] = useState("");
  const [busy,setBusy] = useState(false);
  const [error,setError] = useState("");
  const s = useStyles();
  const [name, rename] = useState("");
  const [description, setDescription] = useState("");
  const [letters, setLetters] = useState("");
  const [color, recolor] = useState<Color>("blue");
  const [avatarMode, setAvatarMode] = useState<"text"|"image">("text");
  const [avatarImage, setAvatarImage] = useState("");
  const initials = letters.trim() || [...name.trim()].slice(0,2).join("");
  return <Modal title="新建智能体" close={close} actions={<>
    <Button onClick={close}>取消</Button>
    <Button appearance="primary" form="create-agent" type="submit" disabled={busy || !name.trim()}>创建</Button>
  </>}>
    <form id="create-agent" className={s.stack} onSubmit={async event => {
      event.preventDefault();
      if (!name.trim() || busy) return;
      setBusy(true);
      try {
        await chatnetCreateAgent({
          name:name.trim(), avatarText:initials, avatarColor:color,
          description:description.trim(),
          avatarImage:avatarMode === "image" && avatarImage ? avatarImage : null,
          providerId:null, modelId:null, modelName:modelName.trim(),
        });
        close();
      } catch (e) { setError(chatError(e)); setBusy(false); }
    }}>
      <Avatar size={64} name={name} initials={initials || undefined} color={color}
        image={avatarMode === "image" && avatarImage ? {src: avatarImage} : undefined}/>
      <Field label="头像类型">
        <Dropdown value={avatarMode === "text" ? "文字头像" : "图片头像"} selectedOptions={[avatarMode]}
          onOptionSelect={(_,d) => setAvatarMode(d.optionValue === "image" ? "image" : "text")}>
          <Option value="text">文字头像</Option>
          <Option value="image">图片头像</Option>
        </Dropdown>
      </Field>
      {avatarMode === "text" ? <>
        <Field label="头像文字"><Input placeholder="默认取名称前两个字" maxLength={2} value={letters} onChange={(_,d) => setLetters(d.value)}/></Field>
        <Field label="头像颜色" hint="创建后将自动分配 UUID 和独立存储空间。">
          <Dropdown value={colors[color]} selectedOptions={[color]}
            onOptionSelect={(_,d) => recolor(avatarColor(d.optionValue ?? ""))}>
            {Object.entries(colors).map(([key,label]) => <Option key={key} value={key}>{label}</Option>)}
          </Dropdown>
        </Field>
      </> : <Field label="头像图片" hint="支持 PNG、JPEG、WebP、GIF，保存至 File/Pictures/avatars/。">
        <input type="file" accept="image/png,image/jpeg,image/webp,image/gif"
          onChange={event => {
            const file = event.target.files?.[0];
            if (!file) return;
            const reader = new FileReader();
            reader.onload = () => setAvatarImage(String(reader.result || ""));
            reader.onerror = () => setError("读取图片失败，请重新选择。");
            reader.readAsDataURL(file);
          }}/>
      </Field>}
      <Field label="角色名称" required><Input maxLength={32} value={name} onChange={(_,d) => rename(d.value)}/></Field>
      <Field label="角色描述" hint="用于角色扮演定位，会显示在聊天欢迎页。">
        <Textarea value={description} onChange={(_,d) => setDescription(d.value)}/>
      </Field>
      <Field label="默认模型（可选）"><Input placeholder="例如：gpt-4o" value={modelName} onChange={(_,d) => setModel(d.value)}/></Field>
      {error && <span role="alert" className={s.dangerIcon}>{error}</span>}
    </form>
  </Modal>;
}
