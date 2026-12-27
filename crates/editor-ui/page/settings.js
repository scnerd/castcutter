// How the person likes the app to behave, whatever the show: the same window from the start page and
// from the editor. What belongs to a show is beside its timeline (tune.js).
import { ask, attempt, button, el, state } from "/app.js";
import { readColours } from "/draw.js";
import * as editor from "/editor.js";
import { detail, report } from "/report.js";
import { again as tips } from "/tips.js";
import { hint } from "/tune.js";

const likes = () => state.preferences;

// Keeps one choice, and shows what it does to the page behind. All of them are sent at once, so one
// waits for the other: two quick ones would undo each other. `value` may be made from the last ones.
let saving = Promise.resolve();
export function keep(name, value) {
  saving = saving.then(() => store(name, value));
  return saving;
}

async function store(name, value) {
  if (typeof value === "function") value = value(likes()[name]);
  const kept = await attempt(() => ask("preferences", { ...likes(), [name]: value }));
  if (!kept) return false;
  state.preferences = kept;
  if (name === "theme") {
    document.documentElement.dataset.theme = kept.theme;
    readColours();
    editor.redraw();
  }
  editor.update();
  return true;
}

const choice = (name, text, options) =>
  el(
    "label",
    { class: "choice" },
    text,
    el(
      "select",
      {
        name,
        onchange: async (e) => {
          const { value } = e.target;
          await keep(name, typeof likes()[name] === "number" ? +value : value);
          e.target.value = String(likes()[name]);
        },
      },
      ...options.map(([value, label]) =>
        el("option", { value, selected: String(likes()[name]) === String(value) }, label),
      ),
    ),
  );

const toggle = (name, text, then) => {
  const box = el("input", {
    type: "checkbox",
    name,
    checked: likes()[name],
    onchange: async () => {
      const kept = await keep(name, box.checked);
      box.checked = likes()[name];
      if (kept) then?.();
    },
  });
  return el("label", { class: "tick" }, box, text);
};

const helper = (name, text, more = {}) => [
  el("label", { for: `helper-${name}` }, text),
  el("input", {
    id: `helper-${name}`,
    type: "text",
    value: likes().helper[name],
    autocomplete: "off",
    spellcheck: false,
    onchange: (e) => {
      const typed = e.target.value.trim();
      keep("helper", (now) => ({ ...now, [name]: typed }));
    },
    ...more,
  }),
];

// How far a newer version is: a text and a button. Only the app's own window knows. `known` is told
// what it says each time.
export function updates(known = () => {}) {
  const says = el("span", { role: "status" });
  const act = button("", async () => draw(await attempt(() => ask("update"))), { class: "link" });
  const why = el("span", { class: "why" });
  const box = el("div", { class: "row updates", hidden: true }, says, act, why);
  const draw = (now) => {
    if (!now) return;
    box.hidden = false;
    if (says.textContent !== now.says) says.textContent = now.says;
    says.hidden = !now.says;
    const broke = detail(now.error);
    if (why.textContent !== (broke?.textContent ?? "")) why.replaceChildren(broke ?? "");
    why.hidden = !broke;
    act.textContent = now.button || "";
    act.hidden = !now.button;
    known(now);
  };
  const look = async () => {
    const now = await ask("updates").catch((error) => (error.status === 404 ? null : undefined));
    if (now === null) return;
    draw(now);
    setTimeout(() => box.isConnected && look(), 500);
  };
  look();
  return box;
}

const section = (title, ...inside) => el("section", { "aria-label": title }, el("h3", {}, title), ...inside);

function versions() {
  const beta = el(
    "div",
    { class: "ticked", hidden: true },
    toggle("beta", "Beta updates", () => attempt(() => ask("track"))),
    ...hint("Off: a beta you already have stays until a newer release is out."),
    el("p", { class: "soft wide" }, "New versions sooner, with less testing."),
  );
  const auto = el("div", { hidden: true }, toggle("updates", "Update automatically"));
  const now = updates((now) => {
    auto.hidden = false;
    beta.hidden = !now.beta;
  });
  return section("Updates", el("p", {}, `Castcutter ${state.version}`), now, auto, beta);
}

function open(back) {
  if (document.querySelector("dialog[open]")) return;
  const close = button("Close", () => box.close());
  const box = el(
    "dialog",
    { id: "preferences", class: "panel", "aria-label": "Settings", onclose: () => {
        box.remove();
        back?.();
      } },
    el("header", { class: "row" }, el("h2", {}, "Settings"), close),
    section(
      "Appearance",
      choice("theme", "Colours", [
        ["system", "As the system"],
        ["dark", "Dark"],
        ["light", "Light"],
      ]),
      tips(),
    ),
    section(
      "Playback",
      choice("around", "Seconds around each cut", [1, 1.5, 2, 3].map((n) => [n, `${n} s`])),
      choice("order", "Order", [
        ["episode", "Episode order"],
        ["sure", "Highest score first"],
        ["unsure", "Least sure first"],
      ]),
      toggle("play_before", "Play before and after"),
      toggle("play_after_drag", "Play after each change"),
      toggle("tape", "Show gap lengths"),
    ),
    section(
      "Language model",
      el("p", { class: "soft" }, "Suggests longer parts to cut, only when you ask."),
      el(
        "div",
        { class: "fields" },
        ...helper("url", "Server", { title: "Any OpenAI-compatible server. The default is Ollama on this computer." }),
        ...helper("model", "Model"),
        ...helper("key", "API key", { type: "password", placeholder: "Optional" }),
      ),
    ),
    versions(),
    section("Help", report()),
  );
  document.body.append(box);
  box.showModal();
}

// The same button wherever it is.
export const gear = () => {
  // A click leaves the keys to the page: Enter does not open it again.
  const node = button("", (e) => open(e.detail ? () => node.blur() : null), { class: "b gear", title: "Settings", "aria-label": "Settings" });
  // A gear: a ring with eight teeth.
  node.innerHTML =
    '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2">' +
    '<circle cx="12" cy="12" r="3"/><circle cx="12" cy="12" r="7"/>' +
    '<path stroke-width="3" d="M12 5V2M12 22v-3M5 12H2M22 12h-3M7.05 7.05 4.93 4.93M19.07 19.07l-2.12-2.12M7.05 16.95l-2.12 2.12M19.07 4.93l-2.12 2.12"/></svg>';
  return node;
};
