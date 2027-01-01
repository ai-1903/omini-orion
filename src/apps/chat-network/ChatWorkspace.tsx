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
import DeleteButton, { useDangerStyles } from "../../components/DeleteButton";
import { useEffect, useRef, useState, type ReactElement } from "react";
import {
  Avatar,
  Button,
  Caption1,
  Dialog,
  DialogSurface,
  DialogBody,
  DialogTitle,
  DialogContent,
  DialogActions,
  Dropdown,
  Option,
  Input,
  MenuDivider,
  Menu,
  MenuTrigger,
  MenuPopover,
  MenuList,
  MenuItem,
  Spinner,
  Text,
  Textarea,
  Title3,
} from "@fluentui/react-components";
import {
  Add20Regular,
  Attach20Regular,
  Camera20Regular,
  Image20Regular,
  MoreHorizontal20Regular,
  ChevronLeft16Regular,
  ChevronRight16Regular,
  Send20Regular,
  Chat20Regular,
  Pin16Filled,
  Document20Regular,
  MoreHorizontalRegular,
  Delete20Regular,
} from "@fluentui/react-icons";
import type { ChatAgent } from "../../lib/chatNet";
import type { Config } from "./AgentStudioView";
import { api, asset, upload, useAction, useResource } from "./chatApi";
import { ErrorBar } from "./ChatControls";
import MarkdownContent from "./MarkdownContent";
type Attachment = { id: string; name: string; url: string; size: number; mimeType: string };
type Message = {
  id: string;
  role: string;
  content: string;
  activeIndex: number;
  variants: { content: string }[];
  attachments: Attachment[];
};
type Conversation = { id: string; title: string; pinned: boolean };
export function Portrait({ agent }: { agent: ChatAgent }) {
  return (
    <Avatar
      name={agent.name}
      initials={agent.avatarText || agent.name.slice(0, 2)}
      image={agent.avatarImage ? { src: asset(agent.avatarImage) } : undefined}
      color="brand"
    />
  );
}
export function AgentPicker({
  agent,
  agents,
  choose,
  disabled,
}: {
  agent: ChatAgent;
  agents: ChatAgent[];
  choose: (uuid: string) => void;
  disabled?: boolean;
}) {
  return (
    <div className="oc-row">
      <Portrait agent={agent} />
      <Dropdown
        aria-label="切换角色"
        style={{ minWidth: 0, flex: 1 }}
        disabled={disabled}
        value={agent.name}
        selectedOptions={[agent.uuid]}
        onOptionSelect={(_, d) => {
          if (d.optionValue) choose(d.optionValue);
        }}
      >
        {agents.map((a) => (
          <Option key={a.uuid} value={a.uuid} text={a.name}>
            <Portrait agent={a} />
            {a.name}
          </Option>
        ))}
      </Dropdown>
    </div>
  );
}
function AttachmentView({ file }: { file: Attachment }) {
  const [open, show] = useState(false);
  const url = asset(file.url);
  if (!/^https?:\/\//i.test(url)) return <Text>{file.name}</Text>;
  if (!file.mimeType?.startsWith("image/"))
    return (
      <Button as="a" className="oc-file" href={url} download={file.name} icon={<Document20Regular />}>
        {file.name}
      </Button>
    );
  return (
    <>
      <button className="oc-thumb" type="button" onClick={() => show(true)}>
        <img src={url} alt={file.name} />
      </button>
      <Dialog open={open} onOpenChange={(_, d) => show(d.open)}>
        <DialogSurface style={{ maxWidth: "min(94vw, 1200px)" }}>
          <DialogBody>
            <DialogTitle>{file.name}</DialogTitle>
            <DialogContent>
              <img className="oc-full" src={url} alt={file.name} />
            </DialogContent>
            <DialogActions>
              <Button onClick={() => show(false)}>关闭</Button>
            </DialogActions>
          </DialogBody>
        </DialogSurface>
      </Dialog>
    </>
  );
}

function Bubble({ message: m, agent, reload }: { message: Message; agent: ChatAgent; reload: () => void }) {
  const user = m.role === "user";
  const content = m.variants?.[m.activeIndex]?.content ?? m.content;
  const [dialog, set] = useState<"edit" | "repeat">(),
    [draft, change] = useState("");
  const { busy, error, run } = useAction();
  const repeat = user ? "重新发送" : "重新回复";
  const path = "/messages/" + m.id + "/";
  function apply(action: string, body: object) {
    void run(async () => {
      await api(path + action, action === "edit" || action === "select" ? "PUT" : "POST", body);
      set(undefined);
      reload();
    });
  }
  const actions = (
    <MenuPopover>
      <MenuList>
        <MenuItem
          onClick={() => {
            change(content);
            set("edit");
          }}
        >
          编辑
        </MenuItem>
        <MenuItem onClick={() => set("repeat")}>{repeat}</MenuItem>
        <MenuItem onClick={() => run(() => navigator.clipboard.writeText(content))}>复制</MenuItem>
      </MenuList>
    </MenuPopover>
  );
  return (
    <div className={"oc-message" + (user ? " oc-user" : "")}>
      {!user && <Portrait agent={agent} />}
      <div className="oc-stack">
        <Caption1>{user ? "我" : agent.name}</Caption1>
        <Menu openOnContext>
          <MenuTrigger disableButtonEnhancement>
            <div className="oc-bubble" data-selectable="true">
              {content && <MarkdownContent text={content} />}
              {m.attachments?.map((file) => (
                <AttachmentView key={file.id} file={file} />
              ))}
            </div>
          </MenuTrigger>
          {actions}
        </Menu>
        <div className="oc-row">
          {m.variants?.length >= 2 && (
            <>
              <Button
                size="small"
                appearance="subtle"
                aria-label="上一个版本"
                icon={<ChevronLeft16Regular />}
                disabled={busy || m.activeIndex <= 0}
                onClick={() => apply("select", { activeIndex: m.activeIndex - 1 })}
              />
              <Caption1>
                {m.activeIndex + 1} / {m.variants.length}
              </Caption1>
              <Button
                size="small"
                appearance="subtle"
                aria-label="下一个版本"
                icon={<ChevronRight16Regular />}
                disabled={busy || m.activeIndex >= m.variants.length - 1}
                onClick={() => apply("select", { activeIndex: m.activeIndex + 1 })}
              />
            </>
          )}
          <Menu>
            <MenuTrigger disableButtonEnhancement>
              <Button
                className="oc-more"
                disabled={busy}
                aria-label="消息操作"
                appearance="subtle"
                size="small"
                icon={<MoreHorizontal20Regular />}
              />
            </MenuTrigger>
            {actions}
          </Menu>
          {busy && <Spinner size="tiny" />}
        </div>
        {!dialog && <ErrorBar error={error} />}
      </div>
      <Dialog
        open={!!dialog}
        onOpenChange={(_, d) => {
          if (!d.open && !busy) set(undefined);
        }}
      >
        <DialogSurface>
          <DialogBody>
            <DialogTitle>{dialog === "edit" ? "编辑消息" : repeat}</DialogTitle>
            <DialogContent>
              <ErrorBar error={error} />
              {dialog === "edit" ? (
                <Textarea
                  aria-label="消息内容"
                  style={{ width: "100%" }}
                  rows={5}
                  value={draft}
                  onChange={(_, d) => change(d.value)}
                />
              ) : user ? (
                "确定重新发送这条消息并生成新的回复吗？"
              ) : (
                "确定让角色重新回复吗？当前回复将保留为历史版本。"
              )}
            </DialogContent>
            <DialogActions>
              <Button disabled={busy} onClick={() => set(undefined)}>
                取消
              </Button>
              <Button
                appearance="primary"
                disabled={busy || (dialog === "edit" && !draft.trim())}
                onClick={() =>
                  dialog === "edit"
                    ? apply("edit", { content: draft })
                    : apply(user ? "edit-resend" : "regenerate", user ? { content } : {})
                }
              >
                {dialog === "edit" ? "保存为新版本" : repeat}
              </Button>
            </DialogActions>
          </DialogBody>
        </DialogSurface>
      </Dialog>
    </div>
  );
}
function AttachMenu({ add, disabled }: { add: (files: File[]) => void; disabled: boolean }) {
  const refs = useRef<(HTMLInputElement | null)[]>([]);
  const items: [string, ReactElement][] = [
    ["添加文件", <Attach20Regular />],
    ["添加图片", <Image20Regular />],
    ["拍照", <Camera20Regular />],
  ];
  return (
    <>
      <Menu>
        <MenuTrigger disableButtonEnhancement>
          <Button disabled={disabled} appearance="subtle" icon={<Add20Regular />} aria-label="添加附件" />
        </MenuTrigger>
        <MenuPopover>
          <MenuList>
            {items.map(([label, icon], i) => (
              <MenuItem key={label} icon={icon} onClick={() => refs.current[i]?.click()}>
                {label}
              </MenuItem>
            ))}
          </MenuList>
        </MenuPopover>
      </Menu>
      {items.map(([label], i) => (
        <input
          hidden
          key={label}
          ref={(el) => {
            refs.current[i] = el;
          }}
          type="file"
          multiple={i !== 2}
          accept={i ? "image/*" : undefined}
          capture={i === 2 ? "environment" : undefined}
          onChange={(e) => {
            add(Array.from(e.target.files ?? []));
            e.target.value = "";
          }}
        />
      ))}
    </>
  );
}
export default function ChatWorkspace({
  agent,
  agents,
  choose,
  active,
}: {
  agent: ChatAgent;
  agents: ChatAgent[];
  choose: (uuid: string) => void;
  active: boolean;
}) {
  const list = useResource<Conversation[]>(
    active ? "/conversations?agentUuid=" + encodeURIComponent(agent.uuid) : "",
  );
  const [selected, select] = useState("");
  const [pending, setPending] = useState<{
    conversation: Conversation;
    action: "重命名" | "移动到" | "删除";
  }>();
  const [value, setValue] = useState("");
  const danger = useDangerStyles();
  const others = agents.filter((a) => a.uuid !== agent.uuid);
  // Hide a removed row immediately, even while the refreshed list is in flight.
  const [removed, setRemoved] = useState<Conversation>();
  const conversations = list.data?.filter((row) => row !== removed);
  const id = selected || conversations?.[0]?.id;
  const messages = useResource<Message[]>(active && id ? "/conversations/" + id + "/messages" : "");
  const config = useResource<Config>(active ? "/agents/" + agent.uuid + "/config" : "");
  const [input, setInput] = useState(""),
    [attachments, attach] = useState<Attachment[]>([]);
  const { busy, error, run } = useAction();
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => {
    end.current?.scrollIntoView({ block: "end" });
  }, [id, messages.data?.length, active]);
  function switchTo(next: string) {
    select(next);
    setInput("");
    attach([]);
  }
  function mutate(
    c: Conversation,
    action: "重命名" | "移动到" | "删除" | "pin" | "duplicate" | "regenerate-title",
  ) {
    void run(async () => {
      const path = "/conversations/" + encodeURIComponent(c.id);
      if (action === "重命名") await api(path, "PUT", { title: value.trim() });
      else if (action === "pin") await api(path, "PUT", { pinned: !c.pinned });
      else if (action === "删除" || action === "移动到") {
        if (action === "删除") await api(path, "DELETE");
        else await api(path + "/move", "POST", { targetAgentUuid: value });
        setRemoved(c);
        if (id === c.id) switchTo(conversations?.find((row) => row.id !== c.id)?.id ?? "");
      } else await api(path + "/" + action, "POST");
      if (action !== "删除" && action !== "移动到" && id) select(id);
      setPending(undefined);
      list.reload();
    });
  }
  async function create() {
    const c = await api<Conversation>("/conversations", "POST", { agentUuid: agent.uuid, title: "新对话" });
    select(c.id);
    list.reload();
    return c.id;
  }
  const disabled = busy || (!input.trim() && !attachments.length) || !list.data;
  function send() {
    if (disabled) return;
    void run(async () => {
      const target = id || (await create());
      try {
        await api("/conversations/" + target + "/messages", "POST", {
          // The hub requires non-empty content even for attachment-only messages.
          content: input.trim() || attachments.map((a) => a.name).join("、"),
          attachments,
          providerId: agent.providerId,
          modelId: agent.modelId,
        });
        setInput("");
        attach([]);
      } finally {
        messages.reload();
        list.reload();
      }
    });
  }
  const basic = config.data?.basic;
  const bg = (url?: string | null) => (url ? "url(" + JSON.stringify(asset(url)) + ")" : "none");
  return (
    <div className="oc-work">
      <aside className="oc-stack">
        <AgentPicker {...{ agent, agents, choose }} disabled={busy} />
        <Button
          appearance="primary"
          icon={<Add20Regular />}
          disabled={busy}
          onClick={() => run(async () => switchTo(await create()))}
        >
          新建对话
        </Button>
        <Caption1>最近对话</Caption1>
        <ErrorBar error={list.error} retry={list.reload} />
        {conversations?.map((c) => (
          <div key={c.id} className="oc-conversation" data-current={c.id === id}>
            <Button
              disabled={busy}
              icon={c.pinned ? <Pin16Filled aria-label="已置顶" /> : <Chat20Regular />}
              appearance="subtle"
              onClick={() => {
                if (id !== c.id) switchTo(c.id);
              }}
            >
              <span title={c.title}>{c.title}</span>
            </Button>
            <Menu>
              <MenuTrigger disableButtonEnhancement>
                <Button
                  disabled={busy}
                  appearance="subtle"
                  size="small"
                  icon={<MoreHorizontalRegular />}
                  aria-label={c.title + " 的对话操作"}
                />
              </MenuTrigger>
              <MenuPopover>
                <MenuList>
                  <MenuItem
                    onClick={() => {
                      setValue(c.title);
                      setPending({ conversation: c, action: "重命名" });
                    }}
                  >
                    重命名
                  </MenuItem>
                  <MenuItem onClick={() => mutate(c, "pin")}>{c.pinned ? "取消置顶" : "置顶"}</MenuItem>
                  <MenuItem onClick={() => mutate(c, "regenerate-title")}>重新生成标题</MenuItem>
                  <MenuItem onClick={() => mutate(c, "duplicate")}>复制</MenuItem>
                  <MenuItem
                    disabled={!others.length}
                    onClick={() => {
                      setValue("");
                      setPending({ conversation: c, action: "移动到" });
                    }}
                  >
                    移动到…
                  </MenuItem>
                  <MenuDivider />
                  <MenuItem
                    className="oc-danger"
                    icon={<Delete20Regular />}
                    onClick={() => setPending({ conversation: c, action: "删除" })}
                  >
                    删除
                  </MenuItem>
                </MenuList>
              </MenuPopover>
            </Menu>
          </div>
        ))}
        {pending && (
          <Dialog
            open
            onOpenChange={(_, d) => {
              if (!busy && !d.open) setPending(undefined);
            }}
          >
            <DialogSurface>
              <DialogBody>
                <DialogTitle className={pending.action === "删除" ? "oc-danger" : undefined}>
                  {pending.action === "移动到" ? "移动对话" : pending.action + "对话"}
                </DialogTitle>
                <DialogContent>
                  <ErrorBar error={error} />
                  {pending.action === "删除" ? (
                    <>确定删除「{pending.conversation.title}」及其全部消息吗？此操作无法撤销。</>
                  ) : pending.action === "重命名" ? (
                    <Input
                      style={{ width: "100%" }}
                      aria-label="对话标题"
                      value={value}
                      onChange={(_, d) => setValue(d.value)}
                    />
                  ) : (
                    <Dropdown
                      aria-label="目标角色"
                      placeholder="选择目标角色"
                      selectedOptions={value ? [value] : []}
                      value={others.find((a) => a.uuid === value)?.name ?? ""}
                      onOptionSelect={(_, d) => setValue(d.optionValue ?? "")}
                    >
                      {others.map((a) => (
                        <Option key={a.uuid} value={a.uuid}>
                          {a.name}
                        </Option>
                      ))}
                    </Dropdown>
                  )}
                </DialogContent>
                <DialogActions>
                  <Button disabled={busy} onClick={() => setPending(undefined)}>
                    取消
                  </Button>
                  <Button
                    appearance="primary"
                    className={pending.action === "删除" ? danger.button : undefined}
                    disabled={busy || (pending.action !== "删除" && !value.trim())}
                    onClick={() => mutate(pending.conversation, pending.action)}
                  >
                    {pending.action === "删除" ? "删除" : "确定"}
                  </Button>
                </DialogActions>
              </DialogBody>
            </DialogSurface>
          </Dialog>
        )}
      </aside>
      <div
        className="oc-thread"
        style={
          {
            "--wide": bg(basic?.chatBackgroundLandscape),
            "--tall": bg(basic?.chatBackgroundPortrait),
          } as React.CSSProperties
        }
      >
        <div className="oc-history">
          <div className="oc-column">
            <ErrorBar error={messages.error} retry={messages.reload} />
            {!messages.error && ((!list.data && !list.error) || (id && !messages.data)) ? (
              <Spinner label="正在读取对话" />
            ) : (
              !messages.data?.length && (
                <div className="oc-welcome">
                  <Portrait agent={agent} />
                  <Title3>{agent.name}</Title3>
                  <Text>{agent.description || "发一条消息，开始对话。"}</Text>
                </div>
              )
            )}
            {messages.data?.map((m) => (
              <Bubble key={m.id} message={m} agent={agent} reload={messages.reload} />
            ))}
            <div ref={end} />
          </div>
        </div>
        <div className="oc-column oc-compose">
          {!pending && <ErrorBar error={error} />}
          <div className="oc-row">
            {attachments.map((a) => (
              <DeleteButton key={a.id} disabled={busy} size="small" icon={<Delete20Regular />}
                aria-label={`移除附件 ${a.name}`} message={`确定移除附件「${a.name}」吗？`}
                onConfirm={() => attach(prev => prev.filter(f => f.id !== a.id))}>
                {a.name}
              </DeleteButton>
            ))}
            {busy && <Spinner size="tiny" label="处理中" />}
          </div>
          <div className="oc-row">
            <AttachMenu
              disabled={busy}
              add={(files) =>
                run(async () => {
                  for (const file of files) {
                    const a = await upload<Attachment>("/attachments", file);
                    attach((prev) => [...prev, a]);
                  }
                })
              }
            />
            <Textarea
              aria-label="消息"
              placeholder="输入消息，按 Enter 发送"
              appearance="outline"
              resize="vertical"
              style={{ flex: 1, minWidth: 0 }}
              rows={2}
              value={input}
              disabled={busy}
              onChange={(_, d) => setInput(d.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                  e.preventDefault();
                  send();
                }
              }}
            />
            <Button appearance="primary" icon={<Send20Regular />} disabled={disabled} onClick={send}>
              发送
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
