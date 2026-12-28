// Leaving an episode from each tab, and coming back to it.
//
// node leave.mjs [SCREENSHOT_FOLDER]
import assert from "node:assert/strict";
import { open } from "./app.mjs";

const speak = (start, line) => line.split(" ").map((text, i) => [text, start + i * 0.5, start + i * 0.5 + 0.4]);
const { page, ok, shot, project, until, ask, run } = await open("Bread 34", 40, {
  Ann: [...speak(2, "Rye needs um more water than wheat."), ["~", 24, 24.6], ...speak(28, "Salt goes in last.")],
  Ben: [...speak(12, "Less um time than that?")],
});
await run(async () => {
  const close = page.locator("#head").getByRole("button", { name: "Close episode" });
  const home = page.getByRole("heading", { name: "Tighten an episode" });
  const back = async () => {
    await page.locator(".recent .open").click();
    await page.waitForSelector("#editor");
  };
  const playing = () => until(async () => (await page.textContent("#again")).startsWith("Pause"), "it to play");
  await page.waitForSelector("#editor");

  for (const tab of ["parts", "cuts", "sounds", "write"]) {
    await page.click(`#tab-${tab}`);
    if (tab === "parts") await page.waitForSelector("#words .word");
    await shot(`leave-${tab}`);
    await close.click();
    await home.waitFor();
    assert.equal(await project(), null, tab);
    await back();
  }
  ok("an episode is closed from every tab, and opens again");

  await page.click("#tab-parts");
  await page.waitForSelector("#words .word");
  await page.locator("#words .word", { hasText: "wheat" }).click();
  await page.keyboard.press("Space");
  await playing();
  await page.waitForTimeout(1500);
  await close.click();
  await home.waitFor();
  assert.equal(await page.locator("#say").isVisible(), false, await page.textContent("#say"));
  await back();
  const heard = await ask("listened");
  assert.ok(heard.some(([from, to]) => to - from > 0.7), `what was heard is kept: ${JSON.stringify(heard)}`);
  ok("closing while it plays stops it, and keeps what was heard");
});
