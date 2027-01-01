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
