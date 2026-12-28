// Buttons with a well-known sign in place of a word. The word is still there for hover text and
// screen readers.
import { button } from "/app.js";

// Each on a square of 24, drawn in the colour of the text.
const SIGNS = {
  back: '<path d="M6 5v14"/><path fill="currentColor" d="M19 5v14L9 12z"/>',
  close: '<path d="M6 6l12 12M18 6 6 18"/>',
  flag: '<path d="M6 21V4h12l-3 4.5 3 4.5H6"/>',
  forget: '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/>',
  gear:
    '<circle cx="12" cy="12" r="3"/><circle cx="12" cy="12" r="7"/>' +
    '<path stroke-width="3" d="M12 5V2M12 22v-3M5 12H2M22 12h-3M7.05 7.05 4.93 4.93M19.07 19.07l-2.12-2.12M7.05 16.95l-2.12 2.12M19.07 4.93l-2.12 2.12"/>',
  next: '<path d="M18 5v14"/><path fill="currentColor" d="M5 5v14l10-7z"/>',
  pause: '<path stroke-width="4" d="M8 5v14M16 5v14"/>',
  play: '<path fill="currentColor" d="M7 4.5v15L19 12z"/>',
  replay: '<path d="M4 4v5h5"/><path d="M4.6 9A8 8 0 1 1 4 13"/>',
  save: '<path d="M4 4h13l3 3v13H4zM8 4v5h7V4M7 20v-7h10v7"/>',
  undo: '<path d="M9 5 4 10l5 5"/><path d="M4 10h10a5 5 0 0 1 0 10h-3"/>',
};

const drawn = document.createElement("template");
function draw(name) {
  drawn.innerHTML =
    '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="none" stroke="currentColor" ' +
    `stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${SIGNS[name]}</svg>`;
  return drawn.content.firstChild;
}

// Shows a sign on a button in place of what it says. `hint` is the key that does the same.
export function sign(node, name, text, hint = node.dataset.hint) {
  if (hint) node.dataset.hint = hint;
  if (node.dataset.sign === name && node.firstChild.textContent === text) return;
  node.dataset.sign = name;
  node.title = hint ? `${text} (${hint})` : text;
  const word = document.createElement("span");
  word.className = "unseen";
  word.textContent = text;
  node.querySelector(".unseen")?.remove();
  node.querySelector("svg")?.remove();
  node.prepend(word, draw(name));
}

export function signed(name, text, act, { hint, ...more } = {}) {
  const node = button("", act, { ...more, class: `b sign ${more.class || ""}` });
  sign(node, name, text, hint);
  return node;
}
