// Runs before the page's own scripts: what the pager needs to hand a click or a key
// on. The page is in no window, so real events of the system do not reach it.
var phText = '';
function phClick(x, y) {
  const e = document.elementFromPoint(x, y);
  if (!e) return '';
  const box = e.closest('textarea,[contenteditable],input:not([type=checkbox]):not([type=radio]):not([type=button]):not([type=submit])');
  if (box) { box.focus(); return 'edit'; }
  (e.closest('button,summary,label,input') || e).click();
  return 'click';
}
function phKey(k) {
  const e = document.activeElement;
  if (!e || e.value === undefined) return '';
  let a = e.selectionStart, b = e.selectionEnd, t = k === '\r' ? '\n' : k;
  if (k === '\x7f') { t = ''; if (a === b) a = Math.max(0, a - 1); }
  else if (k < ' ' && k !== '\r') return '';
  e.setRangeText(t, a, b, 'end');
  e.dispatchEvent(new InputEvent('input', { bubbles: true, data: t }));
  return '';
}
// A page with no window may not write to the clipboard: the pager does it.
Object.defineProperty(navigator, 'clipboard', { value: { writeText: async (t) => { phText = t; } } });
function phCopied() { const t = phText; phText = ''; return t; }
