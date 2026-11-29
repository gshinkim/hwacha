/**
 * Every button names itself on hover. IconButton and the sidebar already use the Radix Tooltip and set aria-label;
 * any other button without a title gets title = its visible text, so the browser shows it.
 * Watches the DOM so buttons added later are covered too.
 */
const name = (b: HTMLButtonElement) => {
  if (b.title || b.getAttribute("aria-label")) return;
  const text = b.textContent?.trim();
  if (text) b.title = text;
  else if (import.meta.env.DEV) console.warn("Button without a name (add aria-label or use IconButton):", b);
};

export const installHoverNames = () => {
  const sweep = (root: ParentNode) => root.querySelectorAll("button").forEach(name);
  sweep(document);
  new MutationObserver((records) => {
    for (const r of records)
      for (const n of r.addedNodes) if (n instanceof HTMLButtonElement) name(n); else if (n instanceof HTMLElement) sweep(n);
  }).observe(document.body, { childList: true, subtree: true });
};
