import { mkdirSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { expect, type APIRequestContext, type Page } from "@playwright/test";

/**
 * The library folder all tests use. A catalog holds photos from one library
 * folder, so tests must not switch folders (the backend refuses once the
 * library has photos).
 */
export const LIBRARY = join(tmpdir(), "picturesque-e2e-library");

export async function call<T>(
  request: APIRequestContext,
  command: string,
  args: unknown,
): Promise<T> {
  const response = await request.post(`/api/commands/${command}`, {
    data: args,
  });
  expect(response.ok(), await response.text()).toBeTruthy();
  return (await response.json()) as T;
}

interface Job {
  source_path: string;
  stage: string;
}

/**
 * The folder all photo tests cull in place. Each test writes its photos
 * into its own subfolder, so the folder grows like a shared library.
 */
export const REVIEW = join(tmpdir(), "picturesque-e2e-review");

/**
 * Writes `files` (name → bytes, optionally with a capture time used as the
 * file's modification time) into the shared review folder, opens it in
 * place and waits until they are catalogued.
 */
export async function importFiles(
  request: APIRequestContext,
  files: Record<string, { bytes: Buffer; time?: Date }>,
): Promise<void> {
  mkdirSync(REVIEW, { recursive: true });
  for (const [name, f] of Object.entries(files)) {
    const path = join(REVIEW, name);
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, f.bytes);
    if (f.time) utimesSync(path, f.time, f.time);
  }
  // The culling tour is tested on its own (tour.spec.ts).
  await call(request, "update_settings", { onboarding: { tour_done: true } });
  const settings = await call<{ open_folder: string | null }>(
    request,
    "get_settings",
    null,
  );
  if (settings.open_folder !== REVIEW)
    await call(request, "open_folder", { path: REVIEW });
  await call(request, "scan_import_sources", {});
  const paths = Object.keys(files).map((name) => join(REVIEW, name));
  await expect
    .poll(
      async () => {
        const jobs = await call<Job[]>(request, "pipeline_jobs", {
          limit: 500,
        });
        return paths.every((p) =>
          jobs.some(
            (j) =>
              j.source_path === p &&
              ["imported", "duplicate", "failed"].includes(j.stage),
          ),
        );
      },
      { timeout: 60_000 },
    )
    .toBe(true);
}

/** A detailed JPEG drawn in the browser, optionally blurred. */
export async function drawn(
  page: Page,
  blur: number,
  hue: number,
): Promise<Buffer> {
  const data = await page.evaluate(
    ([blur, hue]) => {
      const canvas = document.createElement("canvas");
      canvas.width = 2400;
      canvas.height = 1600;
      const ctx = canvas.getContext("2d")!;
      ctx.fillStyle = `hsl(${hue} 50% 45%)`;
      ctx.fillRect(0, 0, 2400, 1600);
      for (let x = 0; x < 2400; x += 24)
        for (let y = 0; y < 1600; y += 24) {
          ctx.fillStyle = (x + y) % 48 === 0 ? "#111" : "#eee";
          ctx.fillRect(x, y, 12, 12);
        }
      ctx.fillStyle = "#000";
      ctx.fillRect(0, 0, 1200, 800);
      let out = canvas;
      if (blur > 0) {
        out = document.createElement("canvas");
        out.width = canvas.width;
        out.height = canvas.height;
        const blurred = out.getContext("2d")!;
        blurred.filter = `blur(${blur}px)`;
        blurred.drawImage(canvas, 0, 0);
      }
      return out.toDataURL("image/jpeg", 0.92).split(",")[1]!;
    },
    [blur, hue],
  );
  return Buffer.from(data, "base64");
}
