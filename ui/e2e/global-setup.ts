import { mkdirSync, rmSync } from "node:fs";
import { LIBRARY, REVIEW } from "./helpers";

/** Every run starts with an empty library and review folder (the dev server's catalog is reset too). */
export default function globalSetup() {
  for (const dir of [LIBRARY, REVIEW]) {
    rmSync(dir, { recursive: true, force: true });
    mkdirSync(dir, { recursive: true });
  }
}
