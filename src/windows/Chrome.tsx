import type { PointerEvent } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { headerDragAllowed, RESIZE_HANDLES, targetHitsChromeControl } from "../lib/chrome";
import "./chrome.css";

export function startHeaderDrag(event: PointerEvent) {
  if (!headerDragAllowed(event.button, targetHitsChromeControl(event.target))) return;
  void getCurrentWindow().startDragging();
}

export function ResizeHandles() {
  return (
    <>
      {RESIZE_HANDLES.map((handle) => (
        <div
          key={handle.direction}
          className={`resize-handle ${handle.className}`}
          onPointerDown={(event) => {
            if (event.button !== 0) return;
            event.preventDefault();
            event.stopPropagation();
            void getCurrentWindow().startResizeDragging(handle.direction);
          }}
        />
      ))}
    </>
  );
}
