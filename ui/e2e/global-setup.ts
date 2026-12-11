import { mkdirSync, rmSync } from "node:fs";
import { REVIEW } from "./helpers";

/** Every run starts with an empty review folder (the dev server's catalog is reset too). */
export default function globalSetup() {
  rmSync(REVIEW, { recursive: true, force: true });
  mkdirSync(REVIEW, { recursive: true });
}
