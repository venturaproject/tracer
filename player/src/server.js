import { createHash } from "node:crypto";
import { createReadStream, createWriteStream } from "node:fs";
import {
  mkdir,
  readFile,
  rename,
  rm,
  stat,
  writeFile,
} from "node:fs/promises";
import { createServer } from "node:http";
import { join, resolve } from "node:path";
import { Readable, Transform } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const publicDirectory = fileURLToPath(new URL("../public/", import.meta.url));

function contentPaths(cacheDirectory, id) {
  if (!/^[a-zA-Z0-9._-]+$/.test(id)) {
    throw new Error("Invalid content ID");
  }

  return {
    content: join(cacheDirectory, `${id}.mp4`),
    partial: join(cacheDirectory, `${id}.mp4.part`),
    partialManifest: join(cacheDirectory, `${id}.mp4.part.json`),
    manifest: join(cacheDirectory, `${id}.manifest.json`),
  };
}

function sendJson(response, statusCode, value) {
  response.writeHead(statusCode, { "content-type": "application/json; charset=utf-8" });
  response.end(JSON.stringify(value));
}

function readRequestJson(request) {
  return new Promise((resolveBody, reject) => {
    let body = "";
    request.setEncoding("utf8");
    request.on("data", chunk => {
      body += chunk;
      if (body.length > 16_384) {
        reject(new Error("Request body is too large"));
        request.destroy();
      }
    });
    request.on("end", () => {
      try {
        resolveBody(body ? JSON.parse(body) : {});
      } catch {
        reject(new Error("Invalid JSON request body"));
      }
    });
    request.on("error", reject);
  });
}

function parseLocalRange(rangeHeader, size) {
  if (!rangeHeader) return null;
  const match = /^bytes=(\d+)-(\d*)$/.exec(rangeHeader);
  if (!match) return false;

  const start = Number(match[1]);
  const end = match[2] ? Number(match[2]) : size - 1;
  if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end) || start > end || start >= size) {
    return false;
  }
  return { start, end: Math.min(end, size - 1) };
}

async function getManifest(centralUrl, id, offline) {
  if (offline) throw new Error("WAN is disabled; cached playback remains available.");
  if (id !== "demo-player") throw new Error("Content not found");

  const response = await fetch(`${centralUrl}/demo/manifest.json`, {
    headers: { accept: "application/json" },
  });
  if (!response.ok) throw new Error(`Central manifest request failed (${response.status})`);
  const manifest = await response.json();
  if (manifest.id !== id || !/^[a-f\d]{64}$/i.test(manifest.sha256) || manifest.size_bytes < 1) {
    throw new Error("Central manifest metadata is invalid");
  }
  return manifest;
}

async function getPlayerStatus(cacheDirectory, id, state) {
  const paths = contentPaths(cacheDirectory, id);
  const download = state.downloads.get(id);
  let cached = false;
  let cachedBytes = 0;
  let partialBytes = 0;

  try {
    const [file, manifestText] = await Promise.all([
      stat(paths.content),
      readFile(paths.manifest, "utf8"),
    ]);
    const cachedManifest = JSON.parse(manifestText);
    if (cachedManifest.sha256 === state.manifestHashes.get(id) && cachedManifest.size_bytes === file.size) {
      cached = true;
      cachedBytes = file.size;
    }
  } catch {
    // Missing metadata or content means the local item is not considered cached.
  }

  if (!cached) {
    try {
      partialBytes = (await stat(paths.partial)).size;
    } catch {
      partialBytes = 0;
    }
  }

  return {
    id,
    offline: state.offline,
    cached,
    cached_bytes: cachedBytes,
    partial_bytes: partialBytes,
    phase: download?.phase ?? (cached ? "cached" : partialBytes > 0 ? "partial" : "empty"),
    total_bytes: download?.totalBytes ?? null,
    error: download?.error ?? null,
  };
}

async function hashFile(path) {
  const hash = createHash("sha256");
  for await (const chunk of createReadStream(path)) hash.update(chunk);
  return hash.digest("hex");
}

async function downloadContent({ centralUrl, cacheDirectory, id, state }) {
  const manifest = await getManifest(centralUrl, id, state.offline);
  const paths = contentPaths(cacheDirectory, id);
  state.manifestHashes.set(id, manifest.sha256);

  try {
    const cached = await stat(paths.content);
    if (cached.size === manifest.size_bytes && await hashFile(paths.content) === manifest.sha256) {
      state.downloads.set(id, {
        phase: "cached",
        currentBytes: cached.size,
        totalBytes: manifest.size_bytes,
        error: null,
      });
      return;
    }
    await rm(paths.content, { force: true });
    await rm(paths.manifest, { force: true });
  } catch {
    // No complete cache exists yet.
  }

  let offset = 0;
  try {
    const partialMetadata = JSON.parse(await readFile(paths.partialManifest, "utf8"));
    if (partialMetadata.sha256 !== manifest.sha256 || partialMetadata.size_bytes !== manifest.size_bytes) {
      await rm(paths.partial, { force: true });
      await rm(paths.partialManifest, { force: true });
    } else {
      offset = (await stat(paths.partial)).size;
    }
  } catch {
    await rm(paths.partial, { force: true });
    await rm(paths.partialManifest, { force: true });
  }
  if (offset === 0) {
    const partialManifestTemporary = `${paths.partialManifest}.tmp`;
    await writeFile(partialManifestTemporary, JSON.stringify(manifest), "utf8");
    await rename(partialManifestTemporary, paths.partialManifest);
  }
  if (offset > 0) {
    try {
      const partialFile = await stat(paths.partial);
      if (partialFile.size !== offset) offset = 0;
    } catch {
      offset = 0;
    }
  }
  if (offset >= manifest.size_bytes) {
    await rm(paths.partial, { force: true });
    await rm(paths.partialManifest, { force: true });
    offset = 0;
  }

  const headers = offset > 0 ? { range: `bytes=${offset}-` } : {};
  const upstream = await fetch(`${centralUrl}/demo/content/${encodeURIComponent(id)}`, {
    headers,
    signal: state.active.get(id).controller.signal,
  });

  let writeOffset = offset;
  if (offset > 0 && upstream.status === 200) {
    // The origin ignored Range; safely restart instead of appending duplicate bytes.
    writeOffset = 0;
  } else if (upstream.status !== (offset > 0 ? 206 : 200) && upstream.status !== 206) {
    throw new Error(`Content request failed (${upstream.status})`);
  }

  if (upstream.status === 206) {
    const contentRange = /^bytes (\d+)-(\d+)\/(\d+)$/.exec(upstream.headers.get("content-range") ?? "");
    if (!contentRange || Number(contentRange[1]) !== writeOffset || Number(contentRange[3]) !== manifest.size_bytes) {
      throw new Error("Origin returned an invalid Content-Range");
    }
  }
  if (!upstream.body) throw new Error("Origin returned an empty content stream");

  const downloadState = state.downloads.get(id);
  downloadState.currentBytes = writeOffset;
  downloadState.totalBytes = manifest.size_bytes;
  const meter = new Transform({
    transform(chunk, _encoding, callback) {
      downloadState.currentBytes += chunk.length;
      callback(null, chunk);
    },
  });
  await pipeline(
    Readable.fromWeb(upstream.body),
    meter,
    createWriteStream(paths.partial, { flags: writeOffset > 0 ? "a" : "w" }),
    { signal: state.active.get(id).controller.signal },
  );

  const partial = await stat(paths.partial);
  if (partial.size !== manifest.size_bytes) {
    throw new Error(`Download incomplete (${partial.size}/${manifest.size_bytes} bytes)`);
  }
  const actualHash = await hashFile(paths.partial);
  if (actualHash !== manifest.sha256) {
    await rm(paths.partial, { force: true });
    await rm(paths.partialManifest, { force: true });
    throw new Error("SHA-256 verification failed; partial content was discarded");
  }

  const manifestTemporary = `${paths.manifest}.tmp`;
  await writeFile(manifestTemporary, JSON.stringify(manifest), "utf8");
  await rename(paths.partial, paths.content);
  await rename(manifestTemporary, paths.manifest);
  await rm(paths.partialManifest, { force: true });
  downloadState.phase = "cached";
  downloadState.currentBytes = manifest.size_bytes;
  downloadState.error = null;
}

function serveFile(request, response, path) {
  stat(path).then(file => {
    const range = parseLocalRange(request.headers.range, file.size);
    if (range === false) {
      response.writeHead(416, {
        "accept-ranges": "bytes",
        "content-range": `bytes */${file.size}`,
      });
      response.end();
      return;
    }

    const start = range?.start ?? 0;
    const end = range?.end ?? file.size - 1;
    response.writeHead(range ? 206 : 200, {
      "accept-ranges": "bytes",
      "cache-control": "no-cache",
      "content-length": end - start + 1,
      "content-type": "video/mp4",
      ...(range ? { "content-range": `bytes ${start}-${end}/${file.size}` } : {}),
    });
    createReadStream(path, { start, end }).pipe(response);
  }).catch(() => sendJson(response, 404, { error: "Content is not cached locally" }));
}

export function createPlayerServer({
  centralUrl = process.env.TRACER_CENTRAL_URL ?? "http://127.0.0.1:8192",
  cacheDirectory = process.env.TRACER_PLAYER_CACHE ?? "./data/cache",
} = {}) {
  const state = {
    active: new Map(),
    downloads: new Map(),
    manifestHashes: new Map(),
    offline: false,
  };
  const resolvedCacheDirectory = resolve(cacheDirectory);

  const server = createServer((request, response) => {
    void (async () => {
      const url = new URL(request.url, "http://player.local");
      const path = url.pathname;
      if (request.method === "GET" && path === "/health") {
        sendJson(response, 200, { status: "ok", service: "tracer-player" });
        return;
      }
      if (request.method === "GET" && path === "/ready") {
        await mkdir(resolvedCacheDirectory, { recursive: true });
        sendJson(response, 200, { status: "ready" });
        return;
      }
      if (request.method === "GET" && path === "/") {
        response.writeHead(200, { "content-type": "text/html; charset=utf-8" });
        response.end(await readFile(join(publicDirectory, "index.html")));
        return;
      }

      const manifestMatch = /^\/api\/manifest\/([^/]+)$/.exec(path);
      if (request.method === "GET" && manifestMatch) {
        const manifest = await getManifest(centralUrl, decodeURIComponent(manifestMatch[1]), state.offline);
        state.manifestHashes.set(manifest.id, manifest.sha256);
        sendJson(response, 200, manifest);
        return;
      }

      const statusMatch = /^\/api\/status\/([^/]+)$/.exec(path);
      if (request.method === "GET" && statusMatch) {
        sendJson(response, 200, await getPlayerStatus(
          resolvedCacheDirectory,
          decodeURIComponent(statusMatch[1]),
          state,
        ));
        return;
      }

      if (request.method === "POST" && path === "/api/offline") {
        const body = await readRequestJson(request);
        state.offline = Boolean(body.offline);
        sendJson(response, 200, { offline: state.offline });
        return;
      }

      const interruptMatch = /^\/api\/download\/([^/]+)\/interrupt$/.exec(path);
      if (request.method === "POST" && interruptMatch) {
        const id = decodeURIComponent(interruptMatch[1]);
        const active = state.active.get(id);
        if (!active) {
          sendJson(response, 409, { error: "No active download to interrupt" });
          return;
        }
        active.controller.abort();
        sendJson(response, 202, { interrupted: true, id });
        return;
      }

      const downloadMatch = /^\/api\/download\/([^/]+)$/.exec(path);
      if (request.method === "POST" && downloadMatch) {
        const id = decodeURIComponent(downloadMatch[1]);
        if (state.offline) {
          sendJson(response, 503, { error: "WAN is disabled; local cache is still available" });
          return;
        }
        if (state.active.has(id)) {
          sendJson(response, 409, { error: "A download is already active" });
          return;
        }

        const controller = new AbortController();
        state.active.set(id, { controller });
        state.downloads.set(id, { phase: "downloading", currentBytes: 0, totalBytes: null, error: null });
        void downloadContent({
          centralUrl,
          cacheDirectory: resolvedCacheDirectory,
          id,
          state,
        }).catch(error => {
          const current = state.downloads.get(id);
          if (current) {
            current.phase = controller.signal.aborted ? "interrupted" : "error";
            current.error = controller.signal.aborted ? null : error.message;
          }
        }).finally(() => state.active.delete(id));
        sendJson(response, 202, { accepted: true, id });
        return;
      }

      const mediaMatch = /^\/media\/([^/]+)$/.exec(path);
      if (request.method === "GET" && mediaMatch) {
        const { content } = contentPaths(resolvedCacheDirectory, decodeURIComponent(mediaMatch[1]));
        serveFile(request, response, content);
        return;
      }

      sendJson(response, 404, { error: "Route not found" });
    })().catch(error => {
      if (!response.headersSent) {
        const statusCode = error.message === "Content not found" ? 404 : 502;
        sendJson(response, statusCode, { error: error.message });
      } else {
        response.destroy(error);
      }
    });
  });

  server.on("close", () => {
    for (const active of state.active.values()) active.controller.abort();
  });
  return server;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const port = Number(process.env.TRACER_PLAYER_PORT ?? 8170);
  const bind = process.env.TRACER_PLAYER_BIND ?? "0.0.0.0";
  const server = createPlayerServer();
  server.listen(port, bind, () => {
    console.log(`Tracer Player listening on http://${bind}:${port}`);
  });
}
