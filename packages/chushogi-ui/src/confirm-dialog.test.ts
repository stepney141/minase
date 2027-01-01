// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { confirmDialogTemplate, createConfirmDialog } from "./confirm-dialog";
import { queryElement } from "./dom";

function setup() {
  document.body.innerHTML = confirmDialogTemplate();
  const view = createConfirmDialog(document.body);
  const dialog = queryElement<HTMLDialogElement>("#confirm-dialog");
  const accept = queryElement<HTMLButtonElement>("#confirm-accept");
  const cancel = queryElement<HTMLButtonElement>("#confirm-cancel");
  const prompt = { title: "対局を投了しますか？", description: "投了すると負けになります。", confirmLabel: "投了" };
  return { view, dialog, accept, cancel, prompt };
}

afterEach(() => document.body.replaceChildren());

it("closes before running the acceptance action synchronously and only once", () => {
  const { view, dialog, accept, prompt } = setup();
  const onAccept = vi.fn(() => expect(dialog.open).toBe(false));
  view.open({ ...prompt, onAccept });
  expect(dialog.open).toBe(true);
  expect(queryElement("#confirm-title").textContent).toBe(prompt.title);
  expect(queryElement("#confirm-description").textContent).toBe(prompt.description);
  expect(accept.textContent).toBe("投了");
  accept.click();
  accept.click();
  expect(onAccept).toHaveBeenCalledOnce();
});

it("dismisses via cancellation or an external close without accepting and supports reopening", () => {
  const { view, dialog, accept, cancel, prompt } = setup();
  const onAccept = vi.fn();
  expect(cancel.textContent).toBe("取消");
  view.open({ ...prompt, onAccept });
  cancel.click();
  expect(dialog.open).toBe(false);
  accept.click();
  expect(onAccept).not.toHaveBeenCalled();

  const onClose = vi.fn();
  dialog.addEventListener("close", onClose);
  view.open({ ...prompt, onAccept });
  view.close();
  expect(dialog.open).toBe(false);
  expect(onClose).toHaveBeenCalledOnce();
  expect(onAccept).not.toHaveBeenCalled();

  const reopened = vi.fn();
  view.open({ ...prompt, onAccept: reopened });
  accept.click();
  expect(reopened).toHaveBeenCalledOnce();
  expect(onAccept).not.toHaveBeenCalled();
});
