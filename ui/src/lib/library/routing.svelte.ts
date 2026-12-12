import type { RejectResult, UndoResult } from "../api";
import { ApiError } from "../api";

/** The last part of a path and the folder before it. */
function split(path: string): [string, string] {
  const at = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return [path.slice(at + 1), path.slice(0, Math.max(at, 0))];
}

/** Backend calls Reject and Undo need (injectable for tests). */
export interface RoutingApi {
  rejectPhoto(photoId: number): Promise<RejectResult>;
  undoLast(): Promise<UndoResult | null>;
}

/** A photo to reject, as the confirmation names it. */
export interface Target {
  id: number;
  name: string;
}

/** What the banner says after an action. */
export interface Message {
  text: string;
  error: boolean;
}

/**
 * Reject (X) and Undo (U): one action at a time, an optional confirmation
 * before rejecting, and the outcome for the banner.
 */
export class Routing {
  busy = $state(false);
  message = $state<Message | null>(null);
  /** Photos waiting for the operator to confirm the reject. */
  confirming = $state<Target[] | null>(null);

  constructor(private readonly api: RoutingApi) {}

  /** What the confirmation asks. */
  get question(): string {
    const t = this.confirming ?? [];
    return t.length === 1
      ? `Reject ${t[0]!.name}?`
      : `Reject ${t.length} photos?`;
  }

  /** Rejects `targets`, after asking when `confirm` is set. Returns the
   * ids rejected (none while waiting for the confirmation). */
  async reject(targets: Target[], confirm: boolean): Promise<number[]> {
    if (this.busy || targets.length === 0) return [];
    if (confirm) {
      this.confirming = targets;
      return [];
    }
    return this.run(targets);
  }

  /** The operator answered the confirmation. */
  async answer(yes: boolean): Promise<number[]> {
    const targets = this.confirming ?? [];
    this.confirming = null;
    return yes ? this.run(targets) : [];
  }

  /** Each photo is its own operation; the first failure stops the rest. */
  private async run(targets: Target[]): Promise<number[]> {
    this.busy = true;
    this.message = null;
    const done: number[] = [];
    try {
      for (const t of targets) {
        await this.api.rejectPhoto(t.id);
        done.push(t.id);
      }
    } catch (e) {
      const rest = targets.length - done.length - 1;
      this.message = {
        text:
          ApiError.from(e).message +
          (rest > 0 ? ` ${rest} more not rejected.` : ""),
        error: true,
      };
    } finally {
      this.busy = false;
    }
    return done;
  }

  /** Undoes the latest action; `null` when nothing was undone. */
  async undo(): Promise<UndoResult | null> {
    if (this.busy) return null;
    this.busy = true;
    this.message = null;
    try {
      const undone = await this.api.undoLast();
      if (!undone) this.message = { text: "Nothing to undo.", error: false };
      else {
        const [name, folder] = split(undone.restored);
        // Not in the open folder when another one was opened since.
        const where = undone.photo_id === null ? folder : "Review";
        this.message = { text: `${name} is back in ${where}.`, error: false };
      }
      return undone;
    } catch (e) {
      this.message = { text: ApiError.from(e).message, error: true };
      return null;
    } finally {
      this.busy = false;
    }
  }
}
