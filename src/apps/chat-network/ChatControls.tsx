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
import { type ReactNode } from "react";
import {
  Button,
  Dropdown,
  Option,
  Field,
  OverlayDrawer,
  DrawerHeader,
  DrawerHeaderTitle,
  DrawerBody,
  DrawerFooter,
  MessageBar,
  MessageBarBody,
} from "@fluentui/react-components";
import { Dismiss20Regular } from "@fluentui/react-icons";
export function ErrorBar({ error, retry }: { error?: string; retry?: () => void }) {
  return error ? (
    <MessageBar intent="error">
      <MessageBarBody>
        {error}{" "}
        {retry && (
          <Button size="small" onClick={retry}>
            重试
          </Button>
        )}
      </MessageBarBody>
    </MessageBar>
  ) : null;
}
export function Choice({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: string;
  options: Record<string, string>;
  onChange: (v: string) => void;
}) {
  return (
    <Field label={label}>
      <Dropdown
        style={{ minWidth: 0 }}
        value={options[value] ?? value}
        selectedOptions={[value]}
        onOptionSelect={(_, d) => onChange(d.optionValue ?? "")}
      >
        {Object.entries(options).map(([id, text]) => (
          <Option key={id} value={id}>
            {text}
          </Option>
        ))}
      </Dropdown>
    </Field>
  );
}
export function Sheet({
  title,
  close,
  children,
  save,
  disabled,
  error,
}: {
  title: string;
  close: () => void;
  children: ReactNode;
  save?: () => void;
  disabled?: boolean;
  error?: string;
}) {
  return (
    <OverlayDrawer
      open
      position="end"
      size="medium"
      onOpenChange={(_, d) => {
        if (!d.open) close();
      }}
    >
      <DrawerHeader>
        <DrawerHeaderTitle
          action={
            <Button appearance="subtle" aria-label="关闭" icon={<Dismiss20Regular />} onClick={close} />
          }
        >
          {title}
        </DrawerHeaderTitle>
      </DrawerHeader>
      <DrawerBody>
        <div className="oc-stack">
          <ErrorBar error={error} />
          {children}
        </div>
      </DrawerBody>
      <DrawerFooter>
        {save && (
          <Button appearance="primary" disabled={disabled} onClick={save}>
            保存
          </Button>
        )}
        <Button onClick={close}>{save ? "取消" : "完成"}</Button>
      </DrawerFooter>
    </OverlayDrawer>
  );
}
