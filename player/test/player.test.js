import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtemp, readFile, readdir, rm, stat } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import test from "node:test";
import { createPlayerServer } from "../src/server.js";

test("Player persists a partial download, resumes with Range, verifies it, and serves local ranges", async t => {
  const data = Buffer.alloc(2 * 1024 * 1024);
  for (let index = 0; index < data.length; index += 1) data[index] = (index * 31) % 251;
  const sha256 = createHash("sha256").update(data).digest("hex");
  const requestedRanges = [];
  const origin = createServer((request, response) => {
    if (request.url === "/demo/manifest.json") {
      response.writeHead(200, { "content-type": "application/json" });
      response.end(JSON.stringify({
        id: "demo-player",
        version: 1,
        title: "Test content",
        content_url: "/demo/content/demo-player",
        sha256,
        size_bytes: data.length,
        license: "test",
      }));
      return;
    }
    if (request.url !== "/demo/content/demo-player") {
      response.writeHead(404).end();
      return;
    }

    const range = request.headers.range;
    requestedRanges.push(range ?? null);
    const start = range ? Number(/^bytes=(\d+)-$/.exec(range)?.[1]) : 0;
    if (!Number.isFinite(start) || start >= data.length) {
      response.writeHead(416).end();
      return;
    }
    response.writeHead(range ? 206 : 200, {
      "accept-ranges": "bytes",
      "content-length": data.length - start,
      ...(range ? { "content-range": `bytes ${start}-${data.length - 1}/${data.length}` } : {}),
      "content-type": "video/mp4",
    });

    let offset = start;
    const sendChunk = () => {
      if (response.destroyed || offset >= data.length) {
        response.end();
        return;
      }
      const end = Math.min(offset + 64 * 1024, data.length);
      response.write(data.subarray(offset, end));
      offset = end;
      setTimeout(sendChunk, 12);
    };
    sendChunk();
  });

  await new Promise(resolve => origin.listen(0, "127.0.0.1", resolve));
  const originUrl = `http://127.0.0.1:${origin.address().port}`;
  const cacheDirectory = await mkdtemp(join(tmpdir(), "tracer-player-test-"));
  let player = createPlayerServer({ centralUrl: originUrl, cacheDirectory });
  await new Promise(resolve => player.listen(0, "127.0.0.1", resolve));
  let playerUrl = `http://127.0.0.1:${player.address().port}`;

  t.after(async () => {
    await new Promise(resolve => player.close(resolve));
    await new Promise(resolve => origin.close(resolve));
    await rm(cacheDirectory, { recursive: true, force: true });
  });

  const started = await fetch(`${playerUrl}/api/download/demo-player`, { method: "POST" });
  assert.equal(started.status, 202);

  let partialBytes = 0;
  for (let attempt = 0; attempt < 100; attempt += 1) {
    const files = await readdir(cacheDirectory);
    const partial = files.find(file => file.endsWith(".part"));
    if (partial) {
      const { size } = await stat(join(cacheDirectory, partial));
      if (size >= 64 * 1024) {
        partialBytes = size;
        break;
      }
    }
    await delay(10);
  }
  assert.ok(partialBytes > 0, "download should persist bytes before interruption");

  const interrupted = await fetch(`${playerUrl}/api/download/demo-player/interrupt`, { method: "POST" });
  assert.equal(interrupted.status, 202);
  let finalPartialBytes = partialBytes;
  for (let attempt = 0; attempt < 100; attempt += 1) {
    const status = await fetch(`${playerUrl}/api/status/demo-player`).then(response => response.json());
    if (status.phase === "interrupted") {
      finalPartialBytes = status.partial_bytes;
      break;
    }
    await delay(10);
  }

  const partialFile = join(cacheDirectory, "demo-player.mp4.part");
  assert.equal((await stat(partialFile)).size, finalPartialBytes);
  assert.ok(finalPartialBytes > 0 && finalPartialBytes < data.length);

  await new Promise(resolve => player.close(resolve));
  player = createPlayerServer({ centralUrl: originUrl, cacheDirectory });
  await new Promise(resolve => player.listen(0, "127.0.0.1", resolve));
  playerUrl = `http://127.0.0.1:${player.address().port}`;

  const resumed = await fetch(`${playerUrl}/api/download/demo-player`, { method: "POST" });
  assert.equal(resumed.status, 202);
  let finalStatus;
  for (let attempt = 0; attempt < 300; attempt += 1) {
    finalStatus = await fetch(`${playerUrl}/api/status/demo-player`).then(response => response.json());
    if (finalStatus.phase === "cached" || finalStatus.phase === "error") break;
    await delay(20);
  }
  assert.equal(finalStatus.phase, "cached", finalStatus.error);
  assert.ok(requestedRanges.some(range => range === `bytes=${finalPartialBytes}-`));
  assert.deepEqual(await readFile(join(cacheDirectory, "demo-player.mp4")), data);

  const localRange = await fetch(`${playerUrl}/media/demo-player`, {
    headers: { range: "bytes=128-255" },
  });
  assert.equal(localRange.status, 206);
  assert.equal(localRange.headers.get("content-range"), `bytes 128-255/${data.length}`);
  assert.deepEqual(Buffer.from(await localRange.arrayBuffer()), data.subarray(128, 256));

  await fetch(`${playerUrl}/api/offline`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ offline: true }),
  });
  const localPlayback = await fetch(`${playerUrl}/media/demo-player`);
  assert.equal(localPlayback.status, 200);
  assert.deepEqual(Buffer.from(await localPlayback.arrayBuffer()), data);
});
