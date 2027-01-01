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
import DeleteButton from "../../components/DeleteButton";
import { Activity, useEffect, useState } from "react";
import {
  Badge,
  Button,
  Card,
  Field,
  Input,
  Spinner,
  Subtitle1,
  Avatar,
  Textarea,
  Text,
  Title3,
} from "@fluentui/react-components";
import { Add20Regular, Chat24Regular, ArrowClockwise20Regular } from "@fluentui/react-icons";
import { BRAND } from "../../lib/brand";
import type { ChatAgent, ChatNetStatus } from "../../lib/chatNet";
import { asset, upload, api, useResource, useAction, type Provider } from "./chatApi";
import { Sheet, ErrorBar } from "./ChatControls";
import ChatWorkspace, { AgentPicker, Portrait } from "./ChatWorkspace";
import AgentStudioView from "./AgentStudioView";
import ProvidersView from "./ProvidersView";
import "./ominiChat.css";
const tabs = { chat: "对话", studio: "角色设置", providers: "模型供应商", console: "控制台" };
type View = keyof typeof tabs;
function CreateAgent({ created }: { created: (id: string) => void }) {
  const [name, set] = useState("");
  const [visible, show] = useState(false);
  const [avatarText, setText] = useState("");
  const [avatarImage, setImage] = useState("");
  const [description, describe] = useState("");
  const { busy, error, run } = useAction();
  const initials = avatarText.trim() || Array.from(name.trim()).slice(0, 2).join("");
  return (
    <>
      <Button appearance="primary" icon={<Add20Regular />} onClick={() => show(true)}>
        新建角色
      </Button>
      {visible && (
        <Sheet
          title="新建角色"
          close={() => {
            if (!busy) show(false);
          }}
          error={error}
          disabled={busy || !name.trim()}
          save={() =>
            run(async () => {
              const a = await api<ChatAgent>("/agents", "POST", {
                name: name.trim(),
                description: description.trim(),
                avatarText: initials,
                avatarColor: "blue",
                avatarImage: avatarImage || undefined,
              });
              created(a.uuid);
            })
          }
        >
          <Field label="角色名称" required>
            <Input value={name} onChange={(_, d) => set(d.value)} />
          </Field>
          <div className="oc-row">
            <Avatar
              size={56}
              color="brand"
              initials={initials}
              image={avatarImage ? { src: asset(avatarImage) } : undefined}
            />
            {avatarImage ? (
              <DeleteButton message="确定移除图片吗？" onConfirm={() => setImage("")}>移除图片</DeleteButton>
            ) : (
              <Field label="文字或表情头像">
                <Input placeholder="例如 🤖" value={avatarText} onChange={(_, d) => setText(d.value)} />
              </Field>
            )}
          </div>
          <Field label="上传头像图片">
            <input
              type="file"
              accept="image/png,image/jpeg,image/webp,image/gif"
              disabled={busy}
              onChange={(e) => {
                const file = e.target.files?.[0];
                e.target.value = "";
                if (file)
                  void run(async () =>
                    setImage((await upload<{ avatarImage: string }>("/avatars", file)).avatarImage),
                  );
              }}
            />
          </Field>
          <Field label="角色描述">
            <Textarea rows={4} value={description} onChange={(_, d) => describe(d.value)} />
          </Field>
        </Sheet>
      )}
    </>
  );
}
function ConsoleView({
  agents,
  open,
  refresh,
}: {
  agents: ChatAgent[];
  open: (id: string) => void;
  refresh: () => void;
}) {
  const status = useResource<ChatNetStatus>("/status");
  const hub = status.data;
  return (
    <div className="oc-page oc-stack oc-dashboard">
      <div className="oc-between">
        <Title3>聊天网络控制台</Title3>
        <Button
          icon={<ArrowClockwise20Regular />}
          onClick={() => {
            status.reload();
            refresh();
          }}
        >
          刷新
        </Button>
      </div>
      <ErrorBar error={status.error} retry={status.reload} />
      {hub && (
        <Card className="oc-hub">
          <div className="oc-between">
            <Subtitle1>{hub.primaryHubName || "本机中枢"}</Subtitle1>
            <Badge color={hub.running ? "success" : "informative"}>{hub.running ? "运行中" : "已停止"}</Badge>
          </div>
          <Text>
            端口 {hub.port} · {hub.dbEncrypted ? "存储已加密" : "存储未加密"} · {hub.devices.length}{" "}
            台配对设备
          </Text>
          {hub.devices.map((d) => (
            <div className="oc-between" key={d.deviceId}>
              {d.name}
              <Badge appearance="tint" color={d.online ? "success" : "informative"}>
                {d.online ? "在线" : "离线"}
              </Badge>
            </div>
          ))}
        </Card>
      )}
      <div className="oc-between">
        <Subtitle1>角色（{agents.length}）</Subtitle1>
        <CreateAgent created={open} />
      </div>
      {agents.map((a) => (
        <Card key={a.uuid}>
          <div className="oc-between">
            <div className="oc-row oc-agent">
              <Portrait agent={a} />
              <div className="oc-details">
                <div className="oc-row">
                  <Text weight="semibold">{a.name}</Text>
                  <Badge appearance="tint">{a.modelName || "未设置模型"}</Badge>
                </div>
                <Text>{a.description || "暂无角色描述"}</Text>
              </div>
            </div>
            <Button onClick={() => open(a.uuid)}>角色设置</Button>
          </div>
        </Card>
      ))}
    </div>
  );
}
export default function OminiChatApp({ initialView = "chat" }: { initialView?: View }) {
  const [view, select] = useState(initialView),
    [uuid, choose] = useState("");
  const agents = useResource<ChatAgent[]>("/agents"),
    providers = useResource<Provider[]>("/providers");
  const list = agents.data ?? [],
    agent = list.find((a) => a.uuid === uuid) ?? list[0];
  const refresh = () => {
    agents.reload();
    providers.reload();
  };
  function open(id: string) {
    choose(id);
    select("studio");
    agents.reload();
  }
  useEffect(() => {
    document.title = BRAND.ominiChatNet.chatProductName + " · " + tabs[view];
  }, [view]);
  return (
    <div className="oc-root">
      <header className="oc-bar">
        <div className="oc-row">
          <Chat24Regular />
          <Subtitle1>{BRAND.ominiChatNet.chatProductName}</Subtitle1>
        </div>
        <nav aria-label="聊天导航">
          {(Object.keys(tabs) as View[]).map((id) => (
            <Button
              key={id}
              appearance="transparent"
              aria-current={view === id ? "page" : undefined}
              onClick={() => select(id)}
            >
              {tabs[id]}
            </Button>
          ))}
        </nav>
      </header>
      <ErrorBar error={agents.error || providers.error} retry={refresh} />
      <main>
        {view === "console" && <ConsoleView agents={list} open={open} refresh={refresh} />}
        {view === "providers" && <ProvidersView providers={providers.data ?? []} reload={providers.reload} />}
        {agent ? (
          <>
            <div hidden={view !== "chat"} style={{ height: "100%" }}>
              <ChatWorkspace
                key={agent.uuid}
                active={view === "chat"}
                agent={agent}
                agents={list}
                choose={choose}
              />
            </div>
            <Activity mode={view === "studio" ? "visible" : "hidden"} key={agent.uuid}>
              <div className="oc-page oc-picker">
                <AgentPicker agent={agent} agents={list} choose={choose} />
              </div>
              <AgentStudioView agent={agent} providers={providers.data ?? []} reload={agents.reload} />
            </Activity>
          </>
        ) : (
          (view === "chat" || view === "studio") && (
            <div className="oc-page">
              {agents.data ? (
                <CreateAgent created={open} />
              ) : (
                !agents.error && <Spinner label="正在读取角色" />
              )}
            </div>
          )
        )}
      </main>
    </div>
  );
}
