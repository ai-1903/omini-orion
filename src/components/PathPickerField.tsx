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
import { useRef, useState } from "react";
import { Button, Field, Input } from "@fluentui/react-components";
import { FolderOpen20Regular } from "@fluentui/react-icons";
import { open, save } from "@tauri-apps/plugin-dialog";
import { isTauri } from "../lib/ipc";

interface PathPickerFieldProps {
  label: string;
  value: string;
  onChange: (value: string) => void;
  mode: "folder" | "file" | "save";
  placeholder?: string;
  hint?: string;
  defaultSaveName?: string;
  disabled?: boolean;
}

export default function PathPickerField({
  label, value, onChange, mode, placeholder, hint, defaultSaveName, disabled,
}: PathPickerFieldProps) {
  const input = useRef<HTMLInputElement>(null);
  const [error, setError] = useState("");

  async function choose() {
    setError("");
    if (!isTauri()) {
      input.current?.focus();
      return;
    }
    try {
      const path = mode === "save"
        ? await save({ defaultPath: value || defaultSaveName })
        : await open({ directory: mode === "folder", multiple: false });
      if (path !== null) onChange(path);
    } catch {
      setError("无法打开选择窗口，请手动输入路径。");
    }
  }

  return (
    <Field label={label} hint={hint} validationMessage={error || undefined}>
      <div style={{ display: "flex", gap: 8 }}>
        <Input ref={input} disabled={disabled} value={value} placeholder={placeholder}
          style={{ flex: 1, minWidth: 0 }}
          onChange={(_, data) => { setError(""); onChange(data.value); }} />
        <Button disabled={disabled} icon={<FolderOpen20Regular />} onClick={choose}>选择</Button>
      </div>
    </Field>
  );
}
