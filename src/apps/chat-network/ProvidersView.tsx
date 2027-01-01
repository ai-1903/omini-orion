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
import { useState } from "react";
import {
  Button,
  Card,
  Badge,
  Dialog,
  DialogSurface,
  DialogBody,
  DialogTitle,
  DialogContent,
  DialogActions,
  Field,
  Input,
  Subtitle1,
  Switch,
  Title3,
  Text,
  tokens,
} from "@fluentui/react-components";
import { Add20Regular, Delete20Regular } from "@fluentui/react-icons";
import { api, useAction, type Provider, type Model } from "./chatApi";
import { ErrorBar, Choice, Sheet } from "./ChatControls";
type Props = { close: () => void; reload: () => void };
function ProviderDrawer({ provider: p, close, reload }: Props & { provider?: Provider }) {
  const [name, setName] = useState(p?.name ?? ""),
    [protocol, setProtocol] = useState(p?.protocol ?? "openai"),
    [baseUrl, setBaseUrl] = useState(p?.baseUrl ?? ""),
    [apiKey, setApiKey] = useState(""),
    [syncToDevices, setSync] = useState(p?.syncToDevices ?? false);
  const { busy, error, run } = useAction();
  return (
    <Sheet
      title={p ? "编辑供应商" : "添加供应商"}
      close={close}
      error={error}
      disabled={busy || !name.trim() || !/^https?:\/\//.test(baseUrl)}
      save={() =>
        run(async () => {
          await api(p ? "/providers/" + p.id : "/providers", p ? "PUT" : "POST", {
            name,
            protocol,
            baseUrl,
            syncToDevices,
            ...(apiKey || !p ? { apiKey } : {}),
          });
          reload();
          close();
        })
      }
    >
      <Field label="名称">
        <Input value={name} onChange={(_, d) => setName(d.value)} />
      </Field>
      <Choice
        label="协议"
        value={protocol}
        options={{ openai: "OpenAI 兼容", anthropic: "Anthropic", gemini: "Gemini" }}
        onChange={setProtocol}
      />
      <Field label="接口地址">
        <Input
          placeholder="https://api.example.com/v1"
          value={baseUrl}
          onChange={(_, d) => setBaseUrl(d.value)}
        />
      </Field>
      <Field label="API 密钥" hint={p ? "留空保留原密钥" : undefined}>
        <Input
          type="password"
          autoComplete="off"
          placeholder={p?.apiKeyPreview}
          value={apiKey}
          onChange={(_, d) => setApiKey(d.value)}
        />
      </Field>
      <Switch label="同步至其他设备" checked={syncToDevices} onChange={(_, d) => setSync(d.checked)} />
      {syncToDevices && <Text>同步内容包含 API 密钥，请仅连接受信任的设备。</Text>}
    </Sheet>
  );
}
function ModelRow({ model: m, reload }: { model: Model; reload: () => void }) {
  const [test, set] = useState<{ ok: boolean; latencyMs: number; message: string }>();
  const { busy, error, run } = useAction();
  return (
    <Card appearance="outline">
      <div className="oc-row">
        <Switch
          label={m.displayName || m.modelId}
          checked={m.enabled}
          disabled={busy}
          onChange={(_, d) =>
            run(async () => {
              await api("/models/" + m.id, "PUT", { enabled: d.checked });
              reload();
            })
          }
        />
        <Button
          disabled={busy}
          onClick={() =>
            run(async () => {
              set(undefined);
              set(await api("/providers/" + m.providerId + "/test-model", "POST", { modelId: m.modelId }));
            })
          }
        >
          测试连通性
        </Button>
        <DeleteButton message={`确定删除模型「${m.modelId}」吗？`}
          aria-label="删除模型"
          icon={<Delete20Regular />}
          disabled={busy}
          onConfirm={() =>
            run(async () => {
              await api("/models/" + m.id, "DELETE");
              reload();
            })
          }
        />
      </div>
      {(error || test) && (
        <Text
          role="status"
          style={{
            color:
              !error && test?.ok ? tokens.colorStatusSuccessForeground1 : tokens.colorStatusDangerForeground1,
          }}
        >
          {error ||
            (test?.ok
              ? `连通 · ${test.latencyMs}ms`
              : /[一-龥]/.test(test?.message ?? "")
                ? test?.message
                : "连接失败，请检查密钥和模型。")}
        </Text>
      )}
    </Card>
  );
}
function ModelDrawer({ provider: p, close, reload }: Props & { provider: Provider }) {
  const [modelId, set] = useState("");
  const { busy, error, run } = useAction();
  const path = "/providers/" + p.id;
  return (
    <Sheet title={p.name + " · 模型管理"} close={close} error={error}>
      <Button
        disabled={busy}
        appearance="primary"
        onClick={() =>
          run(async () => {
            await api(path + "/scan-models", "POST", {});
            reload();
          })
        }
      >
        自动扫描模型
      </Button>
      <div className="oc-row">
        <Input
          aria-label="模型标识"
          placeholder="模型标识"
          value={modelId}
          onChange={(_, d) => set(d.value)}
        />
        <Button
          disabled={busy || !modelId.trim()}
          onClick={() =>
            run(async () => {
              await api(path + "/models", "POST", { modelId: modelId.trim() });
              set("");
              reload();
            })
          }
        >
          手动添加
        </Button>
      </div>
      {p.models.map((m) => (
        <ModelRow key={m.id} model={m} reload={reload} />
      ))}
    </Sheet>
  );
}
export default function ProvidersView({ providers, reload }: { providers: Provider[]; reload: () => void }) {
  const [drawer, set] = useState<{ kind: "provider" | "model"; id?: string }>();
  const danger = useDangerStyles();
  const [deleting, remove] = useState<Provider>();
  const { busy, error, run } = useAction();
  const selected = providers.find((p) => p.id === drawer?.id);
  const props = { close: () => set(undefined), reload };
  return (
    <div className="oc-page oc-stack oc-dashboard">
      <div className="oc-between">
        <Title3>模型供应商</Title3>
        <Button appearance="primary" icon={<Add20Regular />} onClick={() => set({ kind: "provider" })}>
          添加供应商
        </Button>
      </div>
      {!providers.length && <Text>添加供应商后，即可扫描模型并测试连通性。</Text>}
      {providers.map((p) => (
        <Card key={p.id}>
          <div className="oc-between">
            <div className="oc-details">
              <div className="oc-row">
                <Subtitle1>{p.name}</Subtitle1>
                <Badge appearance="outline">{p.protocol}</Badge>
                <Badge appearance="tint" color={p.enabled ? "success" : "informative"}>
                  {p.enabled ? "已启用" : "已停用"} · {p.models.filter((m) => m.enabled).length}/
                  {p.models.length} 个模型已启用
                </Badge>
                <Badge appearance="tint" color={p.syncToDevices ? "brand" : "informative"}>
                  {p.syncToDevices ? "设备同步" : "仅本机"}
                </Badge>
              </div>
              <Text>{p.baseUrl}</Text>
            </div>
            <div className="oc-row">
              <Button onClick={() => set({ kind: "provider", id: p.id })}>编辑</Button>
              <Button onClick={() => set({ kind: "model", id: p.id })}>管理模型（{p.models.length}）</Button>
              <Button
                className={danger.button}
                appearance="primary"
                icon={<Delete20Regular />}
                onClick={() => remove(p)}
              >
                删除
              </Button>
            </div>
          </div>
        </Card>
      ))}
      {deleting && (
        <Dialog
          open
          onOpenChange={(_, d) => {
            if (!busy && !d.open) remove(undefined);
          }}
        >
          <DialogSurface>
            <DialogBody>
              <DialogTitle className="oc-danger">删除供应商</DialogTitle>
              <DialogContent>
                <ErrorBar error={error} />
                确定删除「{deleting.name}」及其模型配置吗？
              </DialogContent>
              <DialogActions>
                <Button disabled={busy} onClick={() => remove(undefined)}>
                  取消
                </Button>
                <Button
                  className={danger.button}
                  appearance="primary"
                  disabled={busy}
                  onClick={() =>
                    run(async () => {
                      await api("/providers/" + deleting.id, "DELETE");
                      remove(undefined);
                      reload();
                    })
                  }
                >
                  删除
                </Button>
              </DialogActions>
            </DialogBody>
          </DialogSurface>
        </Dialog>
      )}
      {drawer?.kind === "provider" && <ProviderDrawer {...props} provider={selected} />}
      {drawer?.kind === "model" && selected && <ModelDrawer {...props} provider={selected} />}
    </div>
  );
}
