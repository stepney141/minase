export interface ShortcutHandlers {
  readonly onStepBack: () => void;
  readonly onStepForward: () => void;
  readonly onRoot: () => void;
  readonly onMainEnd: () => void;
  readonly onNewKifu: () => void;
  readonly onOpenKifu: () => void;
  readonly onSaveKifu: (saveAs: boolean) => void;
}

export function bindWorkspaceShortcuts(
  target: Pick<HTMLElement | Document | Window, "addEventListener" | "removeEventListener">,
  handlers: ShortcutHandlers,
): () => void {
  const keydown = (event: Event): void => {
    if (!(event instanceof KeyboardEvent) || event.defaultPrevented ||
        (event.target instanceof Element && event.target.closest('input, textarea, select, [contenteditable="true"]')) ||
        document.querySelector("dialog[open]")) return;
    let action: (() => void) | undefined;
    if (event.ctrlKey || event.metaKey) {
      switch (event.key.toLowerCase()) {
        case "n": action = handlers.onNewKifu; break;
        case "o": action = handlers.onOpenKifu; break;
        case "s": action = () => handlers.onSaveKifu(event.shiftKey); break;
      }
    } else {
      switch (event.key) {
        case "ArrowLeft": action = handlers.onStepBack; break;
        case "ArrowRight": action = handlers.onStepForward; break;
        case "Home": action = handlers.onRoot; break;
        case "End": action = handlers.onMainEnd; break;
      }
    }
    if (action) { event.preventDefault(); action(); }
  };
  target.addEventListener("keydown", keydown);
  return () => target.removeEventListener("keydown", keydown);
}
