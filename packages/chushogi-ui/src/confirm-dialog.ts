import { queryElement } from "./dom";
import { tr } from "./i18n";

export interface ConfirmDialogOptions {
  readonly title: string;
  readonly description: string;
  readonly confirmLabel: string;
  readonly onAccept: () => void;
}

export interface ConfirmDialog {
  open(options: ConfirmDialogOptions): void;
  close(): void;
}

export function confirmDialogTemplate(): string {
  return `
    <dialog id="confirm-dialog" class="modal confirm-dialog" aria-labelledby="confirm-title" aria-describedby="confirm-description">
      <h2 id="confirm-title"></h2>
      <p id="confirm-description"></p>
      <div class="modal-actions">
        <button id="confirm-cancel" class="secondary-button" type="button" autofocus>${tr({ ja: "取消", en: "Cancel" })}</button>
        <button id="confirm-accept" class="primary-button" type="button"></button>
      </div>
    </dialog>`;
}

export function createConfirmDialog(root: ParentNode): ConfirmDialog {
  const dialog = queryElement<HTMLDialogElement>("#confirm-dialog", root);
  const heading = queryElement("#confirm-title", dialog);
  const message = queryElement("#confirm-description", dialog);
  const cancel = queryElement<HTMLButtonElement>("#confirm-cancel", dialog);
  const accept = queryElement<HTMLButtonElement>("#confirm-accept", dialog);
  let acceptAction: (() => void) | undefined;

  function close(): void {
    acceptAction = undefined;
    dialog.close();
  }

  cancel.addEventListener("click", close);
  dialog.addEventListener("close", () => {
    if (!dialog.open) acceptAction = undefined;
  });
  accept.addEventListener("click", () => {
    if (!dialog.open) return;
    const run = acceptAction;
    if (run === undefined) throw new Error("The open confirm dialog has no acceptance action.");
    close();
    run();
  });

  return {
    open({ title, description, confirmLabel, onAccept }): void {
      heading.textContent = title;
      message.textContent = description;
      accept.textContent = confirmLabel;
      acceptAction = onAccept;
      dialog.showModal();
    },
    close,
  };
}
