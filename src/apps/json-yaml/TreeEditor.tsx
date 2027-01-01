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
import "./tree.css";
import { useTreeDrag, type StartDrag } from "./TreeDrag";
import { useState } from "react";
import {
  Badge,
  Button,
  Card,
  Dropdown,
  Input,
  Menu,
  MenuItem,
  MenuList,
  MenuPopover,
  MenuTrigger,
  Option,
  SplitButton,
  Toast,
  ToastTitle,
  Toaster,
  useId,
  useToastController,
  Switch,
  Text,
  Textarea,
  tokens,
} from "@fluentui/react-components";
import {
  AddRegular,
  ChevronDownRegular,
  ChevronRightRegular,
  ReOrderDotsVerticalRegular,
} from "@fluentui/react-icons";
import DeleteButton, { DeleteDialog } from "../../components/DeleteButton";
import { append, container, createNode, labels, serialize, type Kind, type TreeNode } from "./tree";

type Props = {
  node: TreeNode;
  change: (next: TreeNode) => void;
  collapsed: Set<number>;
  toggle: (id: number) => void;
  parent?: TreeNode;
  index?: number;
  remove?: () => void;
};

type CopyMode = "复制" | "复制键" | "复制值";
type RowProps = Props & {
  start: StartDrag;
  copy: (mode: CopyMode, node: TreeNode, property: boolean) => void;
  move?: (from: number, to: number) => void;
};

export default function TreeEditor(props: Props) {
  const toasterId = useId("tree-copy");
  const { dispatchToast } = useToastController(toasterId);
  const { start, overlay } = useTreeDrag(props.node, (tree, destination) => {
    if (props.collapsed.has(destination)) props.toggle(destination);
    props.change(tree);
  });

  const copy: RowProps["copy"] = async (mode, node, property) => {
    try {
      const prefix = mode === "复制" && property ? JSON.stringify(node.key) + ": " : "";
      await navigator.clipboard.writeText(mode === "复制键" ? node.key : prefix + serialize(node));
      dispatchToast(
        <Toast>
          <ToastTitle>已{mode}</ToastTitle>
        </Toast>,
        { intent: "success" },
      );
    } catch (error) {
      dispatchToast(
        <Toast>
          <ToastTitle>复制失败。{String(error)}</ToastTitle>
        </Toast>,
        { intent: "error" },
      );
    }
  };

  return (
    <div data-tree-root="" style={{ overflowX: "auto", padding: 3 }}>
      <Toaster toasterId={toasterId} timeout={1800} />
      {overlay}
      <TreeRow {...props} start={start} copy={copy} />
    </div>
  );
}

function TreeRow({
  start,
  copy,
  node,
  change,
  collapsed,
  toggle,
  parent,
  index,
  remove,
  move,
}: RowProps) {
  const [pending, setPending] = useState<Kind>();
  const property = parent?.kind === "object";
  const open = !collapsed.has(node.id);
  const group = container(node);
  const name = parent?.kind === "array" ? "#" + index : node.key;
  const setValue = (value: string) => change({ ...node, value });
  function setKind(kind: Kind) {
    change({ ...createNode(kind, node.key), id: node.id });
  }
  function add() {
    if (!open) toggle(node.id);
    change(append(node));
  }

  return (
    <Card
      appearance="outline"
      style={{
        overflow: "visible",
        position: "relative",
        minWidth: 740,
        padding: 10,
        borderColor: tokens.colorNeutralStroke2,
      }}
    >
      <div
        data-tree-row={node.id}
        data-parent={parent?.id}
        data-index={index}
        data-count={group ? node.children.length : undefined}
        style={{ display: "flex", gap: 8, height: "36px", flexShrink: 0, alignItems: "center" }}
      >
        {parent ? (
          <Button
            appearance="transparent"
            style={{
              flex: "0 0 24px",
              minWidth: 0,
              width: 24,
              padding: 0,
              cursor: "grab",
              touchAction: "none",
              userSelect: "none",
            }}
            icon={<ReOrderDotsVerticalRegular />}
            aria-label="拖动排序，或按上下方向键移动"
            onPointerDown={(event) => start(event, node.id, name || "空属性名")}
            onKeyDown={(event) => {
              if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
              event.preventDefault();
              const next = index! + (event.key === "ArrowUp" ? -1 : 1);
              if (parent.children[next]) move?.(index!, next);
            }}
          />
        ) : (
          <span style={{ flex: "0 0 24px" }} />
        )}
        <Button
          style={{
            flex: "0 0 28px",
            minWidth: 0,
            width: 28,
            padding: 0,
            visibility: group ? "visible" : "hidden",
          }}
          appearance="subtle"
          aria-label={open ? "折叠" : "展开"}
          aria-expanded={open}
          icon={open ? <ChevronDownRegular /> : <ChevronRightRegular />}
          onClick={() => toggle(node.id)}
        />
        <div style={{ flex: "0 0 200px", minWidth: 0 }}>
          {!parent ? (
            <Text weight="semibold">根节点</Text>
          ) : parent.kind === "array" ? (
            <Badge appearance="tint">{name}</Badge>
          ) : (
            <Input
              aria-label="属性名"
              placeholder="属性名"
              style={{ width: "100%", minWidth: 0 }}
              value={node.key}
              onChange={(_, d) => change({ ...node, key: d.value })}
            />
          )}
        </div>
        <Dropdown
          aria-label="数据类型"
          style={{ minWidth: 0, width: 148, flex: "0 0 148px", textAlign: "left" }}
          selectedOptions={[node.kind]}
          value={labels[node.kind]}
          onOptionSelect={(_, d) => {
            const kind = d.optionValue as Kind;
            if (!kind || kind === node.kind) return;
            if (node.children.length) setPending(kind);
            else setKind(kind);
          }}
        >
          {Object.entries(labels).map(([kind, label]) => (
            <Option key={kind} value={kind}>
              {label}
            </Option>
          ))}
        </Dropdown>
        {pending && (
          <DeleteDialog
            message="更改类型将移除全部子项，确定继续吗？"
            close={() => setPending(undefined)}
            onConfirm={() => setKind(pending)}
          />
        )}
        <div
          style={{
            display: "flex",
            alignItems: "center",
            height: 32,
            flex: "1 1 160px",
            minWidth: 0,
          }}
        >
          {node.kind === "null" && (
            <Badge color="subtle" appearance="tint">
              null
            </Badge>
          )}
          {node.kind === "boolean" && (
            <Switch
              style={{ margin: 0, height: 32, alignItems: "center" }}
              checked={node.value === "true"}
              label={node.value === "true" ? "真" : "假"}
              onChange={(_, d) => setValue(String(d.checked))}
            />
          )}
          {node.kind === "string" && /[\r\n]/.test(node.value) ? (
            <Textarea
              aria-label="文本"
              value={node.value}
              rows={1}
              resize="none"
              style={{ width: "100%", minWidth: 0, height: 32 }}
              textarea={{ style: { minHeight: 0 } }}
              onChange={(_, d) => setValue(d.value)}
            />
          ) : (
            (node.kind === "string" || node.kind === "number") && (
              <Input
                aria-label={labels[node.kind]}
                placeholder="值"
                style={{ width: "100%", minWidth: 0 }}
                value={node.value}
                onChange={(_, d) => setValue(d.value)}
              />
            )
          )}
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 8, flexShrink: 0 }}>
          {group && (
            <Menu positioning="below-end">
              <MenuTrigger disableButtonEnhancement>
                {(trigger) => (
                  <SplitButton
                    appearance="secondary"
                    icon={<AddRegular />}
                    primaryActionButton={{ onClick: add }}
                    menuButton={{ ...trigger, "aria-label": "复制选项" }}
                  >
                    子项
                  </SplitButton>
                )}
              </MenuTrigger>
              <MenuPopover>
                <MenuList>
                  <MenuItem onClick={() => copy("复制", node, property)}>复制</MenuItem>
                  <MenuItem disabled={!property} onClick={() => copy("复制键", node, property)}>
                    复制键
                  </MenuItem>
                  <MenuItem onClick={() => copy("复制值", node, property)}>复制值</MenuItem>
                </MenuList>
              </MenuPopover>
            </Menu>
          )}
          {remove && (
            <DeleteButton
              message={`确定移除「${name || "空属性名"}」${group ? "及其全部子项" : ""}吗？`}
              onConfirm={remove}
            >
              移除
            </DeleteButton>
          )}
        </div>
      </div>
      {group && open && !node.children.length && (
        <div
          data-tree-row={node.id}
          data-empty="true"
          data-count={0}
          style={{ position: "absolute", bottom: 0, left: 0, right: 0, height: 10 }}
        />
      )}
      {group &&
        open &&
        node.children.map((child, i) => (
          <TreeRow
            start={start}
            copy={copy}
            key={child.id}
            node={child}
            parent={node}
            index={i}
            collapsed={collapsed}
            toggle={toggle}
            change={(next) =>
              change({ ...node, children: node.children.map((c) => (c === child ? next : c)) })
            }
            remove={() => change({ ...node, children: node.children.filter((c) => c !== child) })}
            move={(from, to) => {
              const children = [...node.children];
              children.splice(to, 0, ...children.splice(from, 1));
              change({ ...node, children });
            }}
          />
        ))}
    </Card>
  );
}
