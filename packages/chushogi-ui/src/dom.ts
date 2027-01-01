import { tr } from "./i18n";

export const numberFormatter = new Intl.NumberFormat("ja-JP");

export function queryElement<T extends Element>(
  selector: string,
  root: ParentNode = document,
): T {
  const element = root.querySelector<T>(selector);
  if (element === null) {
    throw new Error(tr({ ja: `必要な画面要素がありません: ${selector}`, en: `Missing required page element: ${selector}` }));
  }
  return element;
}

export function setText(
  selector: string,
  value: string,
  error: boolean,
  root: ParentNode = document,
): void {
  const element = queryElement<HTMLElement>(selector, root);
  element.textContent = value;
  element.classList.toggle("error", error);
}

export function formatOptionalNumber(value: number | undefined): string {
  return value === undefined ? "—" : numberFormatter.format(value);
}
