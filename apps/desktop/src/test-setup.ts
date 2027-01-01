// jsdom does not implement HTMLDialogElement.showModal() or close().
if (typeof HTMLDialogElement !== "undefined") {
  HTMLDialogElement.prototype.showModal ??= function showModal(this: HTMLDialogElement): void {
    if (this.hasAttribute("open")) {
      throw new DOMException("The dialog is already open.", "InvalidStateError");
    }
    this.setAttribute("open", "");
  };
  HTMLDialogElement.prototype.close ??= function close(this: HTMLDialogElement): void {
    if (!this.hasAttribute("open")) {
      return;
    }
    this.removeAttribute("open");
    this.dispatchEvent(new Event("close"));
  };
}
