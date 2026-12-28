// What broke, for the person to look up, and to report as a bug.
import { ask, attempt, button, el } from "/app.js";
import { signed } from "/icons.js";

// The code and cause of an error, if it has them.
export const detail = (error) =>
  error?.code ? el("span", { class: "code" }, `${error.code}: ${error.cause}`) : null;

// Shows what a report has in it. What is shown is what goes to GitHub, whatever breaks meanwhile.
async function open() {
  const now = await attempt(() => ask("report"));
  if (!now || document.getElementById("report")) return;
  const shown = el("pre", { tabIndex: 0, "aria-label": "Report details" });
  const errors = el("input", { type: "checkbox", checked: true, onchange: () => draw() });
  const draw = () => (shown.textContent = now.about + (errors.checked ? now.errors : ""));
  const go = button(
    "Continue on GitHub",
    async () => {
      try {
        await ask("report_bug", shown.textContent);
        box.close();
      } catch (error) {
        why.textContent = error.status === 404 ? "This only works in the app's own window." : error.message;
      }
    },
    { class: "b go" },
  );
  const why = el("p", { role: "alert" });
  const box = el(
    "dialog",
    { id: "report", class: "panel", "aria-label": "Report a bug", onclose: () => box.remove() },
    el("header", { class: "row" }, el("h2", {}, "Report a bug"), signed("close", "Close", () => box.close())),
    el("p", {}, "This is filled in on GitHub, where you add what happened. Reports are public."),
    shown,
    now.errors ? el("label", { class: "tick" }, errors, "Include recent errors") : null,
    why,
    el("div", { class: "row" }, go),
  );
  draw();
  document.body.append(box);
  box.showModal();
}

export const report = () => button("Report a bug", open, { class: "link" });

// A bug in the page itself is only remembered: whatever the person did may have worked all the same.
// Its own words can quote anything, so only its kind and place are kept.
function remember(error) {
  if (!(error instanceof Error)) return;
  const [, file, line] = /\/(\w+\.js):(\d+)/.exec(error.stack || "") || [];
  ask("page_error", `${error.name} at ${file || "page"}:${line || "?"}`).catch(() => {});
}
addEventListener("error", (e) => remember(e.error));
addEventListener("unhandledrejection", (e) => remember(e.reason));
