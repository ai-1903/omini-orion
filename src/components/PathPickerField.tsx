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
