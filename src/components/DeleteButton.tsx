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
import { useState } from "react";
import {
  Button,
  type ButtonProps,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  makeStyles,
  tokens,
} from "@fluentui/react-components";

export const useDangerStyles = makeStyles({
  button: {
    color: tokens.colorNeutralForegroundOnBrand,
    backgroundColor: tokens.colorStatusDangerBackground3,
    ":hover": {
      color: tokens.colorNeutralForegroundOnBrand,
      backgroundColor: tokens.colorStatusDangerBackground3Hover,
    },
    ":active": { backgroundColor: tokens.colorStatusDangerBackground3Pressed },
  },
});

type Confirmation = {
  message: string;
  onConfirm: () => void;
  disabled?: boolean;
};

export function DeleteDialog({
  message,
  onConfirm,
  disabled,
  close,
}: Confirmation & { close: () => void }) {
  const styles = useDangerStyles();
  return (
    <Dialog
      open
      onOpenChange={(_, data) => {
        if (!data.open) close();
      }}
    >
      <DialogSurface>
        <DialogBody>
          <DialogTitle>确认操作</DialogTitle>
          <DialogContent style={{ overflowWrap: "anywhere" }}>{message}</DialogContent>
          <DialogActions>
            <Button onClick={close}>取消</Button>
            <Button
              appearance="primary"
              className={styles.button}
              disabled={disabled}
              onClick={() => {
                close();
                onConfirm();
              }}
            >
              确认
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

export default function DeleteButton({
  message,
  onConfirm,
  ...props
}: Confirmation & Pick<ButtonProps, "size" | "children" | "icon" | "aria-label" | "title">) {
  const styles = useDangerStyles();
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button {...props} appearance="primary" className={styles.button} onClick={() => setOpen(true)} />
      {open && (
        <DeleteDialog
          message={message}
          onConfirm={onConfirm}
          disabled={props.disabled}
          close={() => setOpen(false)}
        />
      )}
    </>
  );
}
