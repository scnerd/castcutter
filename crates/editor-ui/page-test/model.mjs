// The speech model is downloaded once, and what waits for it says so. Run: node model.mjs [SHOTS]
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { createServer } from "node:http";
import { open } from "./app.mjs";

const SIZE = 40 << 20;
const body = Buffer.alloc(SIZE, "model");
// Everyone who asks waits until the test lets them through, or turns them away.
let gate = "wait";
const server = createServer(async (request, answer) => {
  while (gate === "wait") await new Promise((done) => setTimeout(done, 20));
  if (gate === "refuse") return answer.writeHead(503).end();
  const [, from, to] = request.headers.range.match(/bytes=(\d+)-(\d+)/).map(Number);
  if (from > 0 && gate === "one") while (gate === "one") await new Promise((done) => setTimeout(done, 20));
  answer.writeHead(206, { "Content-Length": to - from + 1 }).end(body.subarray(from, to + 1));
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const model = [
  `http://127.0.0.1:${server.address().port}/model.bin`,
  String(SIZE),
  createHash("sha256").update(body).digest("hex"),
];
const said = { Ann: [["well", 1, 2]], Ben: [["well", 3, 4]] };
const { page, ok, shot, ask, until, recordings, run } = await open("Bread 15", 8, said, false, model);
const says = () => page.textContent("#model-says");

await run(async () => {
  await page.waitForSelector("#model");
  gate = "one";
  await until(async () => /^Downloading the speech model, once: 40% of 42 MB$/.test(await says()), "40%");
  await shot("downloading");
  ok("the start page shows how far the download is");

  await ask("open", [recordings]);
  await page.reload();
  await page.getByRole("button", { name: "Find cuts" }).click();
  await page.waitForSelector("progress[value]");
  assert.equal(await page.textContent("#doing"), "Downloading the speech model");
  await shot("waiting-for-it");
  await page.getByRole("button", { name: "Stop" }).click();
  await page.waitForSelector("#name");
  ok("an episode that has to be listened to waits for it, and the waiting can be stopped");

  await ask("close");
  await page.reload();
  gate = "refuse";
  await until(async () => /could not be downloaded/.test(await says()), "the failure", 20);
  assert.match(await page.textContent("#model"), /The server has a problem.*MODEL-HTTP-503: HTTP status 503/);
  await shot("failed-download");
  gate = "all";
  await page.getByRole("button", { name: "Try again" }).click();
  await page.waitForSelector("#model", { state: "detached" });
  assert.equal(await ask("model"), null);
  ok("a download that fails says so, goes on when asked, and is gone from the page once done");
});
server.close();
