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
  assert.equal(await page.locator(`${about} button`).isVisible(), false);
  await says("Version 0.2.0 is installed when you close the app.");
  await shot("update-ready");
  ok("the start page follows an update from the check until it is here");

  const auto = page.getByLabel("Update automatically");
  assert.equal(await auto.isChecked(), true);
  await auto.uncheck();
  await until(async () => (await ask("state")).preferences.updates === false, "the choice is kept");
  await page.reload();
  assert.equal(await auto.isChecked(), false);
  ok("looking for updates can be turned off, and stays off");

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
  await app.page.waitForTimeout(500);
  assert.equal(await app.page.getByLabel("Update automatically").isVisible(), false);
  await app.shot("no-updates");
  app.ok("a build without updates shows only its version");
});
