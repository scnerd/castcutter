// The start page says which version this is and how far a newer one is. The stages are gone through
// by serve.rs: finding and installing an update for real is tried on the installers.
// Run: node updates.mjs [SHOTS]
import assert from "node:assert/strict";
import { open } from "./app.mjs";

const said = { Ann: [["well", 1, 2]] };
const about = "#version";

process.env.UPDATE = "0.2.0";
let app = await open("Bread 16", 4, said, false);
await app.run(async () => {
  const { page, ok, shot, ask, until } = app;
  const says = async (text) => until(async () => (await page.textContent(`${about} [role=status]`)) === text, text);
  const { version } = await ask("state");
  await page.getByRole("button", { name: "Check for updates" }).click();
  assert.match(await page.textContent(about), new RegExp(`Castcutter ${version}`));
  await says("Checking for updates");
  await says("Downloading version 0.2.0");
  assert.equal(await page.locator(`${about} .updates button`).isVisible(), false);
  await says("Version 0.2.0 is installed when you close the app.");
  await shot("update-ready");
  ok("the start page follows an update from the check until it is here");

  const settings = page.locator("#preferences");
  const gear = page.getByRole("button", { name: "Settings", exact: true });
  await gear.click();
  const auto = settings.getByLabel("Update automatically");
  assert.equal(await auto.isChecked(), true);
  await auto.uncheck();
  await until(async () => (await ask("state")).preferences.updates === false, "the choice is kept");
  await page.reload();
  await gear.click();
  assert.equal(await auto.isChecked(), false);
  ok("looking for updates can be turned off, and stays off");

  const beta = settings.getByLabel("Beta updates");
  const now = settings.getByRole("status");
  assert.equal(await beta.isChecked(), false);
  await beta.check();
  await until(async () => (await now.textContent()).startsWith("Version 0.3.0-beta.1 "), "the beta");
  assert.equal((await ask("state")).preferences.beta, true);
  await shot("settings");
  await beta.uncheck();
  await until(async () => (await now.textContent()).startsWith("Version 0.2.0 "), "the release");
  ok("betas come only while they are wanted");
  await page.keyboard.press("Escape");
  // The window is taken off the page just after the key.
  await until(async () => (await settings.count()) === 0, "Settings to close");

  await page.getByRole("button", { name: "Restart to update" }).click();
  await says("Installing the update");
  ok("an update that is here is installed when asked");
});

process.env.UPDATE = "none";
app = await open("Bread 17", 4, said, false);
await app.run(async () => {
  await app.page.getByRole("button", { name: "Check for updates" }).click();
  await app.page.getByText("Up to date").waitFor();
  await app.page.getByRole("button", { name: "Check again" }).waitFor();
  app.ok("it says so when there is no newer version");
});

delete process.env.UPDATE;
app = await open("Bread 18", 4, said, false);
await app.run(async () => {
  await app.page.getByRole("button", { name: "Settings", exact: true }).click();
  await app.page.getByText("Castcutter 0.").last().waitFor();
  await app.page.waitForTimeout(500);
  for (const name of ["Update automatically", "Beta updates"]) assert.equal(await app.page.getByLabel(name).isVisible(), false);
  await app.shot("no-updates");
  app.ok("a build without updates shows only its version");
});
