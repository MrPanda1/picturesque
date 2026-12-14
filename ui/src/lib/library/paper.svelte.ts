import type { PaperStatus } from "../api";
import { ApiError } from "../api";

/** Backend calls the paper count needs (injectable for tests). */
export interface PaperApi {
  paperStatus(): Promise<PaperStatus>;
  setPaperLeft(left: number): Promise<PaperStatus>;
}

/** At or below this many prints left, the count turns amber. */
export const LOW = 10;

/**
 * Prints left in the printer's paper (and ink) pack, as the backend counts
 * them from the prints sent (ADR-0024). Reloaded after every print,
 * reprint and undo; the operator corrects it when the printer disagrees.
 */
export class Paper {
  status = $state<PaperStatus | null>(null);
  error = $state<string | null>(null);
  /** Bumped by each call; an older answer is dropped. */
  private latest = 0;

  constructor(private readonly api: PaperApi) {}

  get level(): "ok" | "low" | "out" {
    const left = this.status?.left ?? Infinity;
    return left <= 0 ? "out" : left <= LOW ? "low" : "ok";
  }

  /** Whether printing `copies` more would go past the end of the pack. */
  runsOut(copies: number): boolean {
    return this.status !== null && copies > this.status.left;
  }

  async load(): Promise<void> {
    const call = ++this.latest;
    try {
      const status = await this.api.paperStatus();
      if (call !== this.latest) return;
      this.status = status;
      this.error = null;
    } catch (e) {
      this.error = ApiError.from(e).message;
    }
  }

  /** Sets the count; whether it was saved. */
  async set(left: number): Promise<boolean> {
    const call = ++this.latest;
    try {
      const status = await this.api.setPaperLeft(left);
      if (call === this.latest) this.status = status;
      this.error = null;
      return true;
    } catch (e) {
      this.error = ApiError.from(e).message;
      return false;
    }
  }
}
