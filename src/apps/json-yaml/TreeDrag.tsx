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
import { useEffect, useRef, type PointerEvent as ReactPointerEvent } from "react";
import { Portal, tokens } from "@fluentui/react-components";
import { moveNode, type TreeNode } from "./tree";

export type StartDrag = (event: ReactPointerEvent, id: number, label: string) => void;

function hitTest(event: PointerEvent, source: Element) {
  const hit = document.elementFromPoint(event.clientX, event.clientY);
  const row = hit?.closest<HTMLElement>("[data-tree-row]");
  if (
    !row ||
    source.contains(row) ||
    row.closest("[data-tree-root]") !== source.closest("[data-tree-root]")
  )
    return;
  const { top, height } = row.getBoundingClientRect();
  const fraction = (event.clientY - top) / height;
  const { treeRow, count, parent, index, empty } = row.dataset;
  if (empty || (count !== undefined && fraction >= 0.25 && fraction <= 0.75)) {
    return {
      element: row.parentElement!,
      position: "inside",
      destination: Number(treeRow),
      slot: Number(count),
    };
  }
  if (!parent) return;
  const after = fraction >= 0.5;
  return {
    element: row,
    position: after ? "after" : "before",
    destination: Number(parent),
    slot: Number(index) + Number(after),
  };
}

export function useTreeDrag(root: TreeNode, commit: (tree: TreeNode, destination: number) => void) {
  const ghost = useRef<HTMLDivElement>(null);
  const cancel = useRef<() => void>(() => {});
  useEffect(() => () => cancel.current(), [root]);

  const start: StartDrag = (event, id, label) => {
    const tag = ghost.current;
    if (!tag || event.button !== 0 || !event.isPrimary) return;
    event.preventDefault();
    cancel.current();
    const handle = event.currentTarget;
    const source = handle.closest("[data-tree-row]")!.parentElement!;
    const pointer = event.pointerId;
    handle.setPointerCapture(pointer);
    handle.setAttribute("data-dragging", "");
    tag.textContent = label;
    const controller = new AbortController();
    const options = { signal: controller.signal };
    let marker: Element | undefined;
    function stop() {
      controller.abort();
      marker?.removeAttribute("data-insert");
      handle.removeAttribute("data-dragging");
      if (handle.hasPointerCapture(pointer)) handle.releasePointerCapture(pointer);
      tag!.hidden = true;
      cancel.current = () => {};
    }
    cancel.current = stop;
    window.addEventListener(
      "pointermove",
      (e) => {
        if (e.pointerId !== pointer) return;
        tag.hidden = false;
        tag.style.transform = `translate3d(${e.clientX + 12}px, ${e.clientY + 12}px, 0)`;
        const target = hitTest(e, source);
        if (marker !== target?.element) marker?.removeAttribute("data-insert");
        marker = target?.element;
        if (target) target.element.dataset.insert = target.position;
      },
      options,
    );
    window.addEventListener(
      "pointerup",
      (e) => {
        if (e.pointerId !== pointer) return;
        const target = hitTest(e, source);
        stop();
        if (target) commit(moveNode(root, id, target.destination, target.slot), target.destination);
      },
      options,
    );
    window.addEventListener(
      "keydown",
      (e) => {
        if (e.key === "Escape") stop();
      },
      options,
    );
    window.addEventListener("blur", stop, options);
    window.addEventListener(
      "pointercancel",
      (e) => {
        if (e.pointerId === pointer) stop();
      },
      options,
    );
    handle.addEventListener("lostpointercapture", stop, options);
  };

  const overlay = (
    <Portal>
      <div
        ref={ghost}
        hidden
        style={{
          position: "fixed",
          top: 0,
          left: 0,
          pointerEvents: "none",
          zIndex: 10000,
          background: tokens.colorBrandBackground2,
          color: tokens.colorBrandForeground1,
          padding: "4px 10px",
          borderRadius: 6,
          boxShadow: tokens.shadow8,
          opacity: 0.9,
          maxWidth: 240,
          whiteSpace: "nowrap",
          overflow: "hidden",
          textOverflow: "ellipsis",
        }}
      />
    </Portal>
  );
  return { start, overlay };
}
