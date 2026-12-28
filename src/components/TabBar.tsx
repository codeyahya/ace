// TabBar.tsx — VS Code-like tab cycling with Ctrl+Tab
// @author cline

import { useEffect, useCallback, useRef, useState } from "react";
import { X } from "lucide-react";
import { revealPath } from "../services/tauri";
import FileTypeIcon from "./FileTypeIcon";
import type { OpenFile } from "../types";
import {
  gitDecorationKind,
  gitStatusClass,
  gitStatusDescription,
  gitStatusForPath,
  gitStatusLetter,
  type GitStatusMap,
} from "../services/gitDecorations";
import { diagnosticFileHasErrors, type DiagnosticErrorPaths } from "../services/diagnostics";

interface TabBarProps {
  openFiles: OpenFile[];
  activeFileId: string | null;
  onTabClick: (path: string) => void;
  onTabClose: (id: string) => void;
  onTabReorder: (sourceId: string, insertIndex: number) => void;
  onRevealInTree: (path: string) => void;
  gitStatuses: GitStatusMap;
  diagnosticErrors: DiagnosticErrorPaths;
}

export default function TabBar({
  openFiles,
  activeFileId,
  onTabClick,
  onTabClose,
  onTabReorder,
  onRevealInTree,
  gitStatuses,
  diagnosticErrors,
}: TabBarProps) {
  const activeTabRef = useRef<HTMLDivElement | null>(null);
  const tabBarRef = useRef<HTMLDivElement | null>(null);
  const dragGestureRef = useRef<{
    sourceId: string;
    pointerId: number;
    startX: number;
    startY: number;
    dragging: boolean;
    insertIndex: number | null;
  } | null>(null);
  const suppressClickRef = useRef(false);
  const suppressClickTimerRef = useRef<number | null>(null);
  const [dragPreview, setDragPreview] = useState<{ sourceId: string; left: number } | null>(null);
  const [contextMenu, setContextMenu] = useState<{ path: string; x: number; y: number } | null>(null);

  useEffect(() => {
    activeTabRef.current?.scrollIntoView({
      behavior: "instant",
      block: "nearest",
      inline: "nearest",
    });
  }, [activeFileId]);

  const cycleTab = useCallback(
    (dir: number) => {
      if (openFiles.length === 0) return;
      const idx = openFiles.findIndex((f) => f.id === activeFileId);
      const next = (idx + dir + openFiles.length) % openFiles.length;
      onTabClick(openFiles[next].path);
    },
    [openFiles, activeFileId, onTabClick],
  );

  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.key !== "Tab") return;
      event.preventDefault();
      cycleTab(event.shiftKey ? -1 : 1);
    };
    document.addEventListener("keydown", handleKey, true);
    return () => document.removeEventListener("keydown", handleKey, true);
  }, [cycleTab]);

  useEffect(() => {
    const handlePointerMove = (event: PointerEvent) => {
      const gesture = dragGestureRef.current;
      if (!gesture || gesture.pointerId !== event.pointerId) return;
      if (!gesture.dragging) {
        if (Math.hypot(event.clientX - gesture.startX, event.clientY - gesture.startY) < 5) return;
        gesture.dragging = true;
      }

      event.preventDefault();
      const tabBar = tabBarRef.current;
      if (!tabBar) return;
      const barBounds = tabBar.getBoundingClientRect();
      if (event.clientY < barBounds.top || event.clientY > barBounds.bottom) {
        gesture.insertIndex = null;
        setDragPreview(null);
        return;
      }

      const remainingTabs = Array.from(
        tabBar.querySelectorAll<HTMLElement>("[data-tab-id]"),
      ).filter((tab) => tab.dataset.tabId !== gesture.sourceId);
      let insertIndex = remainingTabs.length;
      for (let index = 0; index < remainingTabs.length; index += 1) {
        const bounds = remainingTabs[index].getBoundingClientRect();
        if (event.clientX < bounds.left + bounds.width / 2) {
          insertIndex = index;
          break;
        }
      }
      const left = insertIndex === 0
        ? remainingTabs[0]?.getBoundingClientRect().left ?? barBounds.left
        : remainingTabs[insertIndex - 1]?.getBoundingClientRect().right ?? barBounds.right;
      gesture.insertIndex = insertIndex;
      setDragPreview({
        sourceId: gesture.sourceId,
        left: left - barBounds.left + tabBar.scrollLeft,
      });
    };

    const finishPointerGesture = (event: PointerEvent, commit: boolean) => {
      const gesture = dragGestureRef.current;
      if (!gesture || gesture.pointerId !== event.pointerId) return;
      if (commit && gesture.dragging && gesture.insertIndex !== null) {
        suppressClickRef.current = true;
        onTabReorder(gesture.sourceId, gesture.insertIndex);
        if (suppressClickTimerRef.current !== null) {
          window.clearTimeout(suppressClickTimerRef.current);
        }
        suppressClickTimerRef.current = window.setTimeout(() => {
          suppressClickRef.current = false;
          suppressClickTimerRef.current = null;
        }, 350);
      }
      dragGestureRef.current = null;
      setDragPreview(null);
    };

    const handlePointerUp = (event: PointerEvent) => finishPointerGesture(event, true);
    const handlePointerCancel = (event: PointerEvent) => finishPointerGesture(event, false);
    document.addEventListener("pointermove", handlePointerMove);
    document.addEventListener("pointerup", handlePointerUp);
    document.addEventListener("pointercancel", handlePointerCancel);
    return () => {
      document.removeEventListener("pointermove", handlePointerMove);
      document.removeEventListener("pointerup", handlePointerUp);
      document.removeEventListener("pointercancel", handlePointerCancel);
      if (suppressClickTimerRef.current !== null) {
        window.clearTimeout(suppressClickTimerRef.current);
      }
    };
  }, [onTabReorder]);

  useEffect(() => {
    if (!contextMenu) return;
    const close = () => setContextMenu(null);
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    document.addEventListener("pointerdown", close);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", close);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [contextMenu]);

  return (
    <div
      ref={tabBarRef}
      className="tab-bar"
      role="tablist"
      aria-label="Open files"
      data-tab-dragging={dragPreview ? "true" : undefined}
    >
      {openFiles.map((f) => {
        const gitStatus = gitStatusForPath(gitStatuses, f.path);
        const gitKind = gitDecorationKind(gitStatus);
        const gitLetter = gitStatusLetter(gitStatus);
        const gitDescription = gitStatusDescription(gitStatus);
        const hasDiagnosticError = diagnosticFileHasErrors(diagnosticErrors, f.path);
        return (
          <div
            key={f.id}
            ref={f.id === activeFileId ? activeTabRef : undefined}
            className={`tab ${f.id === activeFileId ? "active" : ""} ${f.dirty ? "dirty" : ""}`}
            role="tab"
            aria-selected={f.id === activeFileId}
            data-tab-id={f.id}
            onPointerDown={(event) => {
              if (event.button !== 0 || (event.target instanceof Element && event.target.closest("button"))) return;
              dragGestureRef.current = {
                sourceId: f.id,
                pointerId: event.pointerId,
                startX: event.clientX,
                startY: event.clientY,
                dragging: false,
                insertIndex: null,
              };
            }}
            onContextMenu={(event) => {
              event.preventDefault();
              event.stopPropagation();
              setContextMenu({ path: f.path, x: event.clientX, y: event.clientY });
            }}
            data-dragging={dragPreview?.sourceId === f.id ? "true" : undefined}
            onClick={(event) => {
              if (suppressClickRef.current) {
                suppressClickRef.current = false;
                if (suppressClickTimerRef.current !== null) {
                  window.clearTimeout(suppressClickTimerRef.current);
                  suppressClickTimerRef.current = null;
                }
                event.preventDefault();
                return;
              }
              onTabClick(f.path);
            }}
            onMouseDown={(event) => {
              if (event.button === 1) event.preventDefault();
            }}
            onAuxClick={(event) => {
              if (event.button !== 1) return;
              event.preventDefault();
              event.stopPropagation();
              onTabClose(f.id);
            }}
            title={f.path}
          >
            <FileTypeIcon path={f.path} className="tab-icon" />
            <span className={`tab-name ${gitStatusClass(gitKind)} ${hasDiagnosticError ? "diagnostic-error" : ""}`}>
              {f.path.split(/[\\/]/).filter(Boolean).pop() || f.name}
            </span>
            {hasDiagnosticError && (
              <span className="tab-diagnostic-indicator diagnostic-error" aria-label="File has errors" title="File has errors" />
            )}
            {gitLetter && (
              <span
                className={`tab-git-status ${gitStatusClass(gitKind)} ml-1`}
                aria-label={`Git ${gitDescription}`}
                title={`Git ${gitDescription}`}
              >
                {gitLetter}
              </span>
            )}
            <button
              type="button"
              className="tab-close icon-button"
              aria-label={`Close ${f.name}`}
              onClick={(ev) => {
                ev.stopPropagation();
                onTabClose(f.id);
              }}
            >
              <X size={13} strokeWidth={1.8} aria-hidden="true" />
            </button>
          </div>
        );
      })}
      {dragPreview && (
        <span
          className="tab-insertion-marker"
          aria-hidden="true"
          style={{ left: dragPreview.left }}
        />
      )}
      {contextMenu && (
        <div
          className="explorer-context-menu"
          role="menu"
          style={{ left: contextMenu.x, top: contextMenu.y }}
          onPointerDown={(event) => event.stopPropagation()}
          onContextMenu={(event) => event.preventDefault()}
        >
          <button role="menuitem" onClick={() => { void revealPath(contextMenu.path); setContextMenu(null); }}>Reveal in Explorer</button>
          <button role="menuitem" onClick={() => { onRevealInTree(contextMenu.path); setContextMenu(null); }}>Reveal in File Tree View</button>
          <button role="menuitem" onClick={() => { void navigator.clipboard.writeText(contextMenu.path); setContextMenu(null); }}>Copy Path</button>
        </div>
      )}
    </div>
  );
}
