// What breaks is told with a code and its cause, and a bug report shows all that it has in it (S8, S9).
// Run: node report.mjs [SHOTS]
import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { open } from "./app.mjs";

const SECRET = "Secret Guest";
process.env.UPDATE = "offline";
const app = await open(SECRET, 4, { [SECRET]: [["well", 1, 2]] }, false);
await app.run(async () => {
  const { page, ok, shot, ask, until, folder } = app;
  const box = page.locator("#report");
  const shown = () => box.locator("pre").textContent();
  const toast = page.locator("#say");

  await page.getByRole("button", { name: "Check for updates" }).click();
  await page.locator("#version", { hasText: "UPDATE-DNS: DNS lookup failed" }).waitFor();
  await page.locator("#version", { hasText: "The server's address was not found." }).waitFor();
  await shot("update-failed");
  ok("a check for updates that fails says why, with a code");

  // A file that is no WAV, under a name that must not get out.
  const broken = join(folder, `${SECRET}.wav`);
  writeFileSync(broken, "this is no recording");
  await page.evaluate((path) => dispatchEvent(new CustomEvent("given", { detail: [path] })), broken);
  await toast.locator(".code", { hasText: "AUDIO-WAV: " }).waitFor();
  assert.match(await toast.textContent(), new RegExp(SECRET));
  await shot("broken-file");
  ok("a file that cannot be read has a code too, and the person sees which file it is");

  // What is only refused has nothing to look up.
  await page.evaluate(() => dispatchEvent(new CustomEvent("given", { detail: ["/nowhere.txt"] })));
  await until(async () => /only .wav and .flac/.test(await toast.textContent()), "the refusal");
  assert.equal(await toast.locator(".code, button").count(), 0);
  ok("a refusal has no code");

  // A bug in the page: its words quote something, its place does not.
  await page.evaluate((name) => {
    dispatchEvent(new ErrorEvent("error", { error: new TypeError(`${name} is not a function`) }));
  }, SECRET);
  await until(async () => /PAGE-ERROR/.test((await ask("report")).errors), "the page's error");

  await page.locator("#version").getByRole("button", { name: "Report a bug" }).click();
  await box.waitFor();
  const all = await shown();
  assert.match(all, /^Castcutter \d+\.\d+\.\d+\S*\n.+\nSpeech model: .+\n/);
  for (const code of ["UPDATE-DNS: DNS lookup failed", "AUDIO-WAV: ", "PAGE-ERROR: TypeError at "]) assert.ok(all.includes(code), all);
  assert.ok(!all.includes("Secret") && !all.includes(folder) && !all.includes(".wav"), all);
  await shot("report");
  ok("a report has the version, the system and what broke, and no names or paths");

  await box.getByLabel("Include recent errors").uncheck();
  assert.ok(!(await shown()).includes("UPDATE-DNS"));
  const less = await shown();
  const sent = page.waitForRequest(/\/api\/report_bug/);
  await box.getByRole("button", { name: "Continue on GitHub" }).click();
  assert.equal(JSON.parse(decodeURIComponent(new URL((await sent).url()).search.slice(1))), less);
  await until(async () => (await box.count()) === 0, "the report to close");
  ok("the errors can be left out, and only what is shown goes to GitHub");

  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await page.locator("#preferences").getByRole("button", { name: "Report a bug" }).click();
  await box.waitFor();
  await shot("report-over-settings");
  ok("Settings can report a bug as well");
});
