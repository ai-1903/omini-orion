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
import { useRef, useState } from "react";
import {
  Badge,
  Button,
  Card,
  Caption1,
  Field,
  Input,
  Spinner,
  Subtitle1,
  Switch,
  Tab,
  TabList,
  Text,
  Textarea,
  Title3,
} from "@fluentui/react-components";
import { Add20Regular, Delete20Regular, ArrowUpload20Regular } from "@fluentui/react-icons";
import type { ChatAgent } from "../../lib/chatNet";
import { PageEnter } from "../../components/Motion";
import { api, asset, upload, useAction, useResource, type Provider } from "./chatApi";
import { Choice, ErrorBar, Sheet } from "./ChatControls";

const sections = ["基础设置", "角色设计", "提示词", "记忆", "本地工具", "自定义请求", "正则替换"];
const tools = {
  calculator: "计算器",
  askUser: "询问用户",
  queryLocation: "查询位置",
  queryTime: "查询时间",
  queryClipboard: "查询剪贴板",
};
const profile = {
  callMe: "希望怎么称呼我",
  gender: "性别",
  pronouns: "代词",
  occupation: "职业",
  location: "所在地",
};
const variables = [
  "cur_date",
  "cur_time",
  "cur_datetime",
  "model_id",
  "model_name",
  "locale",
  "timezone",
  "system_version",
  "device_info",
  "battery_level",
  "nickname",
  "assistant_name",
];
type Relation = { id: string; targetName: string; affix: string; description: string };
type Rule = {
  id: string;
  name: string;
  pattern: string;
  replacement: string;
  scope: string;
  mode: string;
  enabled: boolean;
};
type Memory = { id: string; category: string; content: string; importance: number; pinned: boolean };
export type Config = {
  basic: {
    temperature: number;
    topP: number;
    topE: number | null;
    contextCount: number | null;
    reasoningEffort: string;
    maxTokens: number | null;
    stream: boolean;
    chatBackgroundLandscape: string | null;
    chatBackgroundPortrait: string | null;
  };
  character: {
    basicSetting: string;
    appearanceText: string;
    appearanceImages: string[];
    personality: string;
    speechStyle: string;
    exampleDialogues: { id: string; user: string; assistant: string }[];
    relationships: Relation[];
    userProfile: Record<keyof typeof profile, string> & {
      customFields: { id: string; prefix: string; value: string }[];
    };
  };
  prompt: { systemPrompt: string; injectDatetime: boolean };
  memory: {
    enabled: boolean;
    autoExtract: boolean;
    extractModelId: string;
    maxMemories: number;
    minImportance: number;
    extractPrompt: string;
  };
  localTools: Record<keyof typeof tools, boolean>;
  customRequest: { extraBodyJson: string; extraHeadersJson: string };
  regex: { enabled: boolean; rules: Rule[] };
};
type Props = { agent: ChatAgent; providers: Provider[]; reload: () => void };
const keys = <T extends object>(obj: T) => Object.keys(obj) as (keyof T)[];
const uid = () => crypto.randomUUID();
function validJson(value: string) {
  if (!value.trim()) return true;
  try {
    const parsed = JSON.parse(value);
    return parsed !== null && typeof parsed === "object" && !Array.isArray(parsed);
  } catch {
    return false;
  }
}
function remove(label: string, click: () => void) {
  return (
    <DeleteButton message={`确定删除此${label}吗？`}
      aria-label={"删除" + label}
      title={"删除" + label}
      icon={<Delete20Regular />}
      onConfirm={click}
    />
  );
}
function numberField(
  label: string,
  value: number | null,
  change: (v: number) => void,
  min: number,
  max: number,
  step = 1,
  clear?: () => void,
  disabled = false,
) {
  return (
    <Field label={label}>
      <Input
        type="number"
        min={min}
        max={max}
        step={step}
        disabled={disabled}
        placeholder="默认"
        value={value == null ? "" : String(value)}
        onChange={(_, d) => {
          if (!d.value && clear) clear();
          else change(Number(d.value));
        }}
        onBlur={(e) => {
          if (!e.target.validity.valid)
            change(Math.min(max, Math.max(min, Math.round(Number(e.target.value) / step) * step)));
        }}
      />
    </Field>
  );
}
function toggle(label: string, value: boolean, change: (v: boolean) => void) {
  return <Switch label={label} checked={value} onChange={(_, d) => change(d.checked)} />;
}
function field(label: string, value: string, change: (v: string) => void) {
  return (
    <Field label={label}>
      <Input value={value} onChange={(_, d) => change(d.value)} />
    </Field>
  );
}
function Pictures({
  label,
  images,
  change,
  multi = false,
}: {
  label: string;
  images: string[];
  change: (urls: string[]) => void;
  multi?: boolean;
}) {
  const ref = useRef<HTMLInputElement>(null);
  const { busy, error, run } = useAction();
  return (
    <div className="oc-row">
      <input
        hidden
        type="file"
        ref={ref}
        accept="image/*"
        multiple={multi}
        onChange={(e) => {
          const files = Array.from(e.target.files ?? []);
          e.target.value = "";
          if (files.length)
            void run(async () => {
              const urls = await Promise.all(
                files.map(
                  async (file) =>
                    (await upload("/assets/" + (multi ? "appearances" : "backgrounds"), file)).url,
                ),
              );
              change(multi ? [...images, ...urls] : urls);
            });
        }}
      />
      <Button icon={<ArrowUpload20Regular />} disabled={busy} onClick={() => ref.current?.click()}>
        {busy ? "正在上传" : label}
      </Button>
      {images.map((url, i) => (
        <div className="oc-row" key={i}>
          <img width={80} height={56} style={{ objectFit: "cover" }} alt={label} src={asset(url)} />
          {remove("图片", () => change(images.filter((_, n) => n !== i)))}
        </div>
      ))}
      <ErrorBar error={error} />
    </div>
  );
}
const categories: Record<string, string> = {
  relationship: "人物与关系",
  event: "重要剧情与事件",
  worldview: "世界观与设定",
  user_profile: "用户偏好与习惯",
  character_state: "角色状态与秘密",
  other: "其他记忆",
};
function Memories({ path }: { path: string }) {
  const list = useResource<Memory[]>(path);
  const [draft, set] = useState<Omit<Memory, "id">>();
  const { busy, error, run } = useAction();
  return (
    <>
      <div className="oc-between">
        <Subtitle1>记忆列表</Subtitle1>
        <Button
          icon={<Add20Regular />}
          onClick={() => set({ content: "", category: "relationship", importance: 3, pinned: false })}
        >
          添加记忆
        </Button>
      </div>
      <ErrorBar error={list.error || (!draft ? error : "")} retry={list.reload} />
      {list.data?.map((m) => (
        <Card appearance="outline" key={m.id}>
          <div className="oc-between">
            <div className="oc-row">
              <Badge appearance="tint">{categories[m.category] ?? m.category}</Badge>
              <Badge appearance="outline">重要性 {m.importance} / 5</Badge>
            </div>
            <div className="oc-row">
              {toggle("置顶", m.pinned, (pinned) =>
                run(async () => {
                  await api("/memories/" + m.id, "PUT", { pinned });
                  list.reload();
                }),
              )}
              {remove("记忆", () =>
                run(async () => {
                  await api("/memories/" + m.id, "DELETE");
                  list.reload();
                }),
              )}
            </div>
          </div>
          <Text>{m.content}</Text>
        </Card>
      ))}
      {draft && (
        <Sheet
          title="添加记忆"
          close={() => set(undefined)}
          disabled={!draft.content.trim() || busy}
          error={error}
          save={() =>
            run(async () => {
              await api(path, "POST", draft);
              set(undefined);
              list.reload();
            })
          }
        >
          <Field label="内容">
            <Textarea
              rows={5}
              value={draft.content}
              onChange={(_, d) => set({ ...draft, content: d.value })}
            />
          </Field>
          <Choice
            label="分类"
            value={draft.category}
            options={categories}
            onChange={(category) => set({ ...draft, category })}
          />
          {numberField("重要性", draft.importance, (importance) => set({ ...draft, importance }), 1, 5)}
          {toggle("置顶", draft.pinned, (pinned) => set({ ...draft, pinned }))}
        </Sheet>
      )}
    </>
  );
}
export default function AgentStudioView(props: Props) {
  const config = useResource<Config>("/agents/" + props.agent.uuid + "/config");
  return config.data ? (
    <Editor {...props} initial={config.data} key={props.agent.uuid} />
  ) : config.error ? (
    <ErrorBar error={config.error} retry={config.reload} />
  ) : (
    <Spinner label="正在加载角色设置" />
  );
}
function Editor({ agent, providers, reload, initial }: Props & { initial: Config }) {
  const [section, select] = useState(0);
  const [config, set] = useState(initial),
    [modelId, setModel] = useState(agent.modelId ?? "");
  const [relation, rel] = useState<Relation>(),
    [rule, edit] = useState<Rule>();
  const [saved, mark] = useState(false);
  const { busy, error, run } = useAction();
  const { basic: b, character: c, prompt: p, memory: m, regex: r, customRequest: q } = config;
  const u = c.userProfile;
  const models = providers.flatMap((provider) =>
    provider.models
      .filter((model) => (provider.enabled && model.enabled) || model.id === modelId)
      .map((model) => ({ ...model, label: provider.name + " · " + (model.displayName || model.modelId) })),
  );
  const options = Object.fromEntries(models.map((model) => [model.id, model.label]));
  const invalid = keys(q).some((key) => !validJson(q[key]));
  function update(fn: (next: Config) => void) {
    mark(false);
    set((prev) => {
      const next = structuredClone(prev);
      fn(next);
      return next;
    });
  }
  function save() {
    void run(async () => {
      await api("/agents/" + agent.uuid + "/config", "PUT", config);
      if (modelId !== (agent.modelId ?? "")) {
        const model = models.find((item) => item.id === modelId);
        await api("/agents", "PUT", {
          uuid: agent.uuid,
          name: agent.name,
          providerId: model?.providerId ?? "",
          modelId: model?.id ?? "",
          modelName: model?.displayName || model?.modelId || "",
        });
      }
      mark(true);
      reload();
    });
  }
  const focus = useRef<HTMLTextAreaElement | null>(null);
  function area(label: string, value: string, change: (text: string) => void, rows = 3) {
    return (
      <Field label={label}>
        <Textarea
          rows={rows}
          resize="vertical"
          value={value}
          onFocus={(e) => {
            focus.current = e.target;
          }}
          onChange={(_, d) => change(d.value)}
        />
      </Field>
    );
  }
  const helper = (
    <div className="oc-stack">
      <Caption1>可用变量 · 点击插入到当前文本框，日期和时间变化可能影响提示词缓存。</Caption1>
      <div className="oc-row">
        {variables.map((v, i) => (
          <Button
            size="small"
            key={v}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => {
              const el = focus.current?.isConnected
                ? focus.current
                : document.querySelector<HTMLTextAreaElement>(".oc-editor textarea");
              if (!el) return;
              el.focus();
              el.setRangeText("{" + v + "}", el.selectionStart, el.selectionEnd, "end");
              el.dispatchEvent(new Event("input", { bubbles: true }));
            }}
          >
            {"{" + v + "}" + (i < 3 ? " ⚠️" : "")}
          </Button>
        ))}
      </div>
    </div>
  );
  let patternError = false;
  if (rule)
    try {
      new RegExp(rule.pattern);
    } catch {
      patternError = true;
    }
  return (
    <div className="oc-page oc-stack">
      <div className="oc-between oc-save">
        <Title3>角色设置 · {agent.name}</Title3>
        <div className="oc-row">
          {invalid && <Text>请修正自定义请求中的 JSON</Text>}
          {saved && <Text role="status">已保存</Text>}
          <Button appearance="primary" disabled={busy || invalid} onClick={save}>
            保存
          </Button>
        </div>
      </div>
      <ErrorBar error={error} />
      <div className="oc-split">
        <TabList vertical selectedValue={section} onTabSelect={(_, d) => select(Number(d.value))}>
          {sections.map((s, i) => (
            <Tab key={s} value={i}>
              {s}
            </Tab>
          ))}
        </TabList>
        <PageEnter key={section}>
          <Card className="oc-editor">
            <Subtitle1>{sections[section]}</Subtitle1>
            {section === 0 && (
              <>
                <Choice
                  label="聊天模型"
                  value={modelId}
                  options={{ "": "未选择模型", ...options }}
                  onChange={(v) => {
                    mark(false);
                    setModel(v);
                  }}
                />
                <div className="oc-grid">
                  {numberField(
                    "温度",
                    b.temperature,
                    (v) => update((x) => (x.basic.temperature = v)),
                    0,
                    2,
                    0.01,
                  )}
                  {numberField("Top P", b.topP, (v) => update((x) => (x.basic.topP = v)), 0, 1, 0.01)}
                  {numberField(
                    "Top E",
                    b.topE,
                    (v) => update((x) => (x.basic.topE = v)),
                    0,
                    1,
                    0.01,
                    () => update((x) => (x.basic.topE = null)),
                  )}
                  <div>
                    {numberField(
                      "上下文数量",
                      b.contextCount,
                      (v) => update((x) => (x.basic.contextCount = v)),
                      1,
                      1000000,
                      1,
                      undefined,
                      b.contextCount == null,
                    )}
                    {toggle("不限", b.contextCount == null, (v) =>
                      update((x) => (x.basic.contextCount = v ? null : 20)),
                    )}
                  </div>
                  <Choice
                    label="思考强度"
                    value={b.reasoningEffort}
                    options={{ off: "关闭", low: "低", medium: "中", high: "高", max: "极限" }}
                    onChange={(v) => update((x) => (x.basic.reasoningEffort = v))}
                  />
                  {numberField(
                    "最大 Token",
                    b.maxTokens,
                    (v) => update((x) => (x.basic.maxTokens = v)),
                    1,
                    10000000,
                    1,
                    () => update((x) => (x.basic.maxTokens = null)),
                  )}
                </div>
                {toggle("流式输出", b.stream, (v) => update((x) => (x.basic.stream = v)))}
                {(["chatBackgroundLandscape", "chatBackgroundPortrait"] as const).map((key, i) => (
                  <Pictures
                    key={key}
                    label={(i ? "竖屏" : "横屏") + "聊天背景"}
                    images={b[key] ? [b[key]] : []}
                    change={(urls) => update((x) => (x.basic[key] = urls[0] ?? null))}
                  />
                ))}
              </>
            )}
            {section === 1 && (
              <>
                {helper}
                {area("角色基础设定", c.basicSetting, (v) => update((x) => (x.character.basicSetting = v)))}
                {area("外观设计", c.appearanceText, (v) => update((x) => (x.character.appearanceText = v)))}
                <Pictures
                  multi
                  label="上传外观图片"
                  images={c.appearanceImages}
                  change={(urls) => update((x) => (x.character.appearanceImages = urls))}
                />
                {area("性格设计", c.personality, (v) => update((x) => (x.character.personality = v)))}
                {area("语言风格", c.speechStyle, (v) => update((x) => (x.character.speechStyle = v)))}
                <div className="oc-between">
                  <Subtitle1>示例对话</Subtitle1>
                  <Button
                    icon={<Add20Regular />}
                    onClick={() => {
                      const id = uid();
                      update((x) => x.character.exampleDialogues.push({ id, user: "", assistant: "" }));
                    }}
                  >
                    添加一个对话对
                  </Button>
                </div>
                {c.exampleDialogues.map((pair, i) => (
                  <Card appearance="outline" key={pair.id}>
                    <div className="oc-between">
                      对话 {i + 1}
                      {remove("对话对", () => update((x) => x.character.exampleDialogues.splice(i, 1)))}
                    </div>
                    {area(
                      "用户",
                      pair.user,
                      (v) => update((x) => (x.character.exampleDialogues[i].user = v)),
                      2,
                    )}
                    {area(
                      "角色",
                      pair.assistant,
                      (v) => update((x) => (x.character.exampleDialogues[i].assistant = v)),
                      2,
                    )}
                  </Card>
                ))}
                <div className="oc-between">
                  <Subtitle1>关系画像</Subtitle1>
                  <Button
                    icon={<Add20Regular />}
                    onClick={() => rel({ id: uid(), targetName: "", affix: "", description: "" })}
                  >
                    添加关系
                  </Button>
                </div>
                {c.relationships.map((item, i) => (
                  <Card key={item.id} appearance="outline">
                    <div className="oc-between">
                      <Text weight="semibold">
                        {item.targetName} {item.affix}
                      </Text>
                      <div>
                        <Button onClick={() => rel(item)}>编辑</Button>
                        {remove("关系", () => update((x) => x.character.relationships.splice(i, 1)))}
                      </div>
                    </div>
                    {item.description}
                  </Card>
                ))}
                <Subtitle1>用户画像</Subtitle1>
                <div className="oc-grid">
                  {keys(profile).map((k) => (
                    <div key={k}>
                      {field(profile[k], u[k], (v) => update((x) => (x.character.userProfile[k] = v)))}
                    </div>
                  ))}
                </div>
                <Text weight="semibold">其他自定义段</Text>
                {u.customFields.map((row, i) => (
                  <div className="oc-row" key={row.id}>
                    {field("前缀", row.prefix, (v) =>
                      update((x) => (x.character.userProfile.customFields[i].prefix = v)),
                    )}
                    {field("内容", row.value, (v) =>
                      update((x) => (x.character.userProfile.customFields[i].value = v)),
                    )}
                    {remove("自定义段", () =>
                      update((x) => x.character.userProfile.customFields.splice(i, 1)),
                    )}
                  </div>
                ))}
                <Button
                  icon={<Add20Regular />}
                  onClick={() => {
                    const id = uid();
                    update((x) => x.character.userProfile.customFields.push({ id, prefix: "", value: "" }));
                  }}
                >
                  添加自定义段
                </Button>
              </>
            )}
            {section === 2 && (
              <>
                {helper}
                {area("系统提示词", p.systemPrompt, (v) => update((x) => (x.prompt.systemPrompt = v)), 10)}
                {toggle("注入日期和时间", p.injectDatetime, (v) =>
                  update((x) => (x.prompt.injectDatetime = v)),
                )}
                <Caption1>注入到每次发送消息的最末尾，不影响提示词缓存</Caption1>
              </>
            )}
            {section === 3 && (
              <>
                {toggle("启用记忆", m.enabled, (v) => update((x) => (x.memory.enabled = v)))}
                {toggle("自动提取记忆", m.autoExtract, (v) => update((x) => (x.memory.autoExtract = v)))}
                <Choice
                  label="提取模型"
                  value={m.extractModelId}
                  options={{ "": "使用当前聊天模型", ...options }}
                  onChange={(v) => update((x) => (x.memory.extractModelId = v))}
                />
                <div className="oc-grid">
                  {numberField(
                    "最大记忆数量",
                    m.maxMemories,
                    (v) => update((x) => (x.memory.maxMemories = v)),
                    1,
                    100000,
                  )}
                  {numberField(
                    "最低重要性",
                    m.minImportance,
                    (v) => update((x) => (x.memory.minImportance = v)),
                    1,
                    5,
                  )}
                </div>
                {area("提取提示词", m.extractPrompt, (v) => update((x) => (x.memory.extractPrompt = v)))}
                <Memories path={"/agents/" + agent.uuid + "/memories"} />
              </>
            )}
            {section === 4 &&
              keys(tools).map((k) => (
                <div key={k}>
                  {toggle(tools[k], config.localTools[k], (v) => update((x) => (x.localTools[k] = v)))}
                </div>
              ))}
            {section === 5 &&
              keys(q).map((k) => (
                <Field
                  key={k}
                  label={k === "extraBodyJson" ? "额外请求体 JSON" : "额外请求头 JSON"}
                  validationMessage={validJson(q[k]) ? undefined : "请输入有效的 JSON 对象。"}
                >
                  <Textarea
                    rows={7}
                    value={q[k]}
                    onChange={(_, d) => update((x) => (x.customRequest[k] = d.value))}
                  />
                </Field>
              ))}
            {section === 6 && (
              <>
                {toggle("启用正则替换", r.enabled, (v) => update((x) => (x.regex.enabled = v)))}
                <Button
                  icon={<Add20Regular />}
                  onClick={() =>
                    edit({
                      id: uid(),
                      name: "",
                      pattern: "",
                      replacement: "",
                      scope: "both",
                      mode: "visual_only",
                      enabled: true,
                    })
                  }
                >
                  添加正则规则
                </Button>
                {r.rules.map((item, i) => (
                  <Card key={item.id} appearance="outline">
                    <div className="oc-between">
                      {toggle(item.name, item.enabled, (v) => update((x) => (x.regex.rules[i].enabled = v)))}
                      <div>
                        <Button onClick={() => edit(item)}>编辑</Button>
                        {remove("规则", () => update((x) => x.regex.rules.splice(i, 1)))}
                      </div>
                    </div>
                    <code>
                      {item.pattern} → {item.replacement}
                    </code>
                  </Card>
                ))}
              </>
            )}
          </Card>
        </PageEnter>
      </div>
      {relation && (
        <Sheet
          title={c.relationships.some((a) => a.id === relation.id) ? "编辑关系" : "添加关系"}
          close={() => rel(undefined)}
          disabled={!relation.targetName.trim()}
          save={() => {
            update((x) => {
              const list = x.character.relationships;
              const i = list.findIndex((a) => a.id === relation.id);
              list[i < 0 ? list.length : i] = relation;
            });
            rel(undefined);
          }}
        >
          {field("关系对象", relation.targetName, (targetName) => rel({ ...relation, targetName }))}
          {field("自定义词缀", relation.affix, (affix) => rel({ ...relation, affix }))}
          {area("关系描述", relation.description, (description) => rel({ ...relation, description }))}
        </Sheet>
      )}
      {rule && (
        <Sheet
          title={r.rules.some((a) => a.id === rule.id) ? "编辑正则规则" : "添加正则规则"}
          disabled={!rule.name.trim() || !rule.pattern || patternError}
          error={patternError ? "正则表达式无效。" : undefined}
          close={() => edit(undefined)}
          save={() => {
            update((x) => {
              const list = x.regex.rules;
              const i = list.findIndex((a) => a.id === rule.id);
              list[i < 0 ? list.length : i] = rule;
            });
            edit(undefined);
          }}
        >
          {field("规则名称", rule.name, (name) => edit({ ...rule, name }))}
          {field("正则表达式", rule.pattern, (pattern) => edit({ ...rule, pattern }))}
          {field("替换内容", rule.replacement, (replacement) => edit({ ...rule, replacement }))}
          <Choice
            label="作用范围"
            value={rule.scope}
            options={{ user: "用户", assistant: "角色", both: "双方" }}
            onChange={(scope) => edit({ ...rule, scope })}
          />
          <Choice
            label="应用方式"
            value={rule.mode}
            options={{ visual_only: "仅显示", replace_only: "仅替换", both: "全部" }}
            onChange={(mode) => edit({ ...rule, mode })}
          />
          {toggle("启用规则", rule.enabled, (enabled) => edit({ ...rule, enabled }))}
        </Sheet>
      )}
    </div>
  );
}
