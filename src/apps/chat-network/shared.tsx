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
import type { ReactNode } from "react";
import { useState } from "react";
import {
  Button, Caption1, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface,
  DialogTitle, Subtitle1, makeStyles, tokens,
} from "@fluentui/react-components";
import { Copy16Regular, Dismiss20Regular } from "@fluentui/react-icons";
import { StaggerItem } from "../../components/Motion";

export const useStyles = makeStyles({
  deleteBanner: {
    borderTop: `3px solid ${tokens.colorStatusDangerBorderActive}`,
    backgroundColor: tokens.colorStatusDangerBackground1,
  },
  dangerIcon: { color: tokens.colorStatusDangerForeground1 },
  layout: {
    display: "grid", gridTemplateColumns: "180px minmax(0, 1fr)", gap: "20px", alignItems: "start",
    "@media (max-width: 680px)": { gridTemplateColumns: "minmax(0, 1fr)" },
  },
  nav: {
    "@media (max-width: 680px)": { flexDirection: "row", flexWrap: "wrap", "& button": { paddingInline: "6px" } },
  },
  card: { padding: "clamp(14px, 3vw, 28px)", gap: "16px", overflowWrap: "anywhere" },
  bar: { marginBottom: "20px", padding: "18px 24px", gap: "14px" },
  row: { display: "flex", alignItems: "center", flexWrap: "wrap", gap: "8px" },
  stack: { display: "grid", gap: "6px", flex: "1 1 220px", minWidth: 0, overflowWrap: "anywhere" },
  muted: { color: tokens.colorNeutralForeground2 },
  icon: {
    display: "grid", placeItems: "center", width: "40px", height: "40px",
    borderRadius: tokens.borderRadiusLarge, backgroundColor: tokens.colorBrandBackground2,
    color: tokens.colorBrandForeground1,
  },
  item: {
    display: "flex", alignItems: "center", flexWrap: "wrap", gap: "12px",
    paddingTop: "16px", borderTop: `1px solid ${tokens.colorNeutralStroke2}`,
  },
  mono: { fontFamily: tokens.fontFamilyMonospace, fontSize: "12px", overflowWrap: "anywhere" },
  diff: { display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 260px), 1fr))", gap: "12px", marginBlock: "16px" },
});

export function Header({title, hint, children}: {title: string; hint: string; children: ReactNode}) {
  const s = useStyles();
  return <div className={s.row}>
    <div className={s.stack}><Subtitle1>{title}</Subtitle1><Caption1 className={s.muted}>{hint}</Caption1></div>
    <div className={s.row}>{children}</div>
  </div>;
}

export function Row({index, children, onClick}: {index: number; children: ReactNode; onClick?: () => void}) {
  const s = useStyles();
  return <StaggerItem delay={Math.min(index, 6) * 35}>
    <div className={s.item} onClick={onClick} style={{cursor: onClick && "pointer"}}>{children}</div>
  </StaggerItem>;
}

export function Copy({value, label}: {value: string; label: string}) {
  const [feedback, setFeedback] = useState("");
  return <Button size="small" appearance="subtle" icon={<Copy16Regular />} aria-label={label} title={label}
    onClick={async () => {
      try { await navigator.clipboard.writeText(value); setFeedback("已复制"); }
      catch { setFeedback("请手动复制"); }
    }}>{feedback || undefined}</Button>;
}

export function Modal({title, close, actions, children, wide}: {
  title: string; close: () => void; actions?: ReactNode; children: ReactNode; wide?: boolean;
}) {
  return <Dialog open onOpenChange={(_, d) => { if (!d.open) close(); }}>
    <DialogSurface style={{maxWidth: wide ? 920 : 460}}>
      <DialogBody>
        <DialogTitle action={<Button appearance="subtle" icon={<Dismiss20Regular />} aria-label="关闭" onClick={close}/>}>{title}</DialogTitle>
        <DialogContent>{children}</DialogContent>
        {actions != null && <DialogActions style={{flexWrap:"wrap"}}>{actions}</DialogActions>}
      </DialogBody>
    </DialogSurface>
  </Dialog>;
}
