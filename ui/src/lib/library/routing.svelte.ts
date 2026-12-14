import type {
  OpenOperation,
  PrintResult,
  RejectResult,
  ResolveAction,
  ResolveResult,
  UndoResult,
} from "../api";
import { ApiError } from "../api";

/** The last part of a path and the folder before it. */
function split(path: string): [string, string] {
  const at = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return [path.slice(at + 1), path.slice(0, Math.max(at, 0))];
}

/** Backend calls Print, Reject and Undo need (injectable for tests). */
export interface RoutingApi {
  printPhoto(
    photoId: number,
    copies: number,
    rejectRest?: boolean,
  ): Promise<PrintResult>;
  reprintPhoto(operation: number, copies: number): Promise<PrintResult>;
  rejectPhoto(photoId: number): Promise<RejectResult>;
  undoLast(): Promise<UndoResult | null>;
  openOperations(): Promise<OpenOperation[]>;
  recoveryReport(): Promise<string[]>;
  resolveOperation(
    operation: number,
    action: ResolveAction,
  ): Promise<ResolveResult>;
}

function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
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
 * Print (P), Reject (X) and Undo (U): one action at a time, an optional
 * confirmation before rejecting, a print that stopped halfway waiting for
 * the operator, and the outcome for the banner.
 */
export class Routing {
  busy = $state(false);
  message = $state<Message | null>(null);
  /** Photos waiting for the operator to confirm the reject. */
  confirming = $state<Target[] | null>(null);
  /** An operation waiting for the operator: a print that stopped
   * halfway (send the rest or cancel), or a reject or undo whose files
   * are not all in one place (fixed by hand, then dismissed). */
  unfinished = $state<OpenOperation | null>(null);

  /** Called after every action, done or not: copies may have reached
   * Print either way (the paper count follows). */
  onchange: () => void = () => {};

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

  /** Rejects each photo in turn; the first failure stops the rest. */
  private run(targets: Target[]): Promise<number[]> {
    return this.each(
      targets,
      (t) => this.api.rejectPhoto(t.id).then(() => null),
      "rejected",
    );
  }

  /** Prints `copies` of each photo in turn; the first failure stops the
   * rest. With `rejectRest` (one photo only), the other photos of its
   * series are rejected too. Returns the ids printed. */
  async print(
    targets: Target[],
    copies: number,
    rejectRest = false,
  ): Promise<number[]> {
    if (this.busy || targets.length === 0) return [];
    const rest = rejectRest && targets.length === 1;
    let stopped = false;
    const done = await this.each(
      targets,
      async (t) => {
        const r = await this.api.printPhoto(t.id, copies, rest);
        const sent = `Sent ${plural(r.file_names.length, "copy", "copies")} of ${t.name} to Print.`;
        const rejected =
          r.rejected.length > 0
            ? ` Rejected ${plural(r.rejected.length, "other photo")} of its series.`
            : "";
        stopped = r.not_rejected !== null;
        return sent + rejected + (r.not_rejected ? ` ${r.not_rejected}` : "");
      },
      "printed",
    );
    // Part of the series is still in Review: worth the operator's eye.
    if (stopped && this.message)
      this.message = { ...this.message, error: true };
    return done;
  }

  /** Sends `copies` more copies of a printed photo (its print
   * `operation`) from Completed; whether it went. */
  async reprint(
    target: { operation: number; name: string },
    copies: number,
  ): Promise<boolean> {
    if (this.busy) return false;
    const done = await this.each(
      [{ id: target.operation, name: target.name }],
      async (t) => {
        const r = await this.api.reprintPhoto(t.id, copies);
        return `Sent ${plural(r.file_names.length, "copy", "copies")} of ${t.name} to Print again.`;
      },
      "reprinted",
    );
    return done.length > 0;
  }

  /** Runs `action` on each target; a string it returns is the banner. */
  private async each(
    targets: Target[],
    action: (t: Target) => Promise<string | null>,
    verb: string,
  ): Promise<number[]> {
    this.busy = true;
    this.message = null;
    const done: number[] = [];
    let said: string[] = [];
    try {
      for (const t of targets) {
        const text = await action(t);
        if (text) said = [...said, text];
        done.push(t.id);
      }
      if (said.length > 0)
        this.message = {
          text: said.length === 1 ? said[0]! : `Printed ${said.length} photos.`,
          error: false,
        };
    } catch (e) {
      const err = ApiError.from(e);
      const rest = targets.length - done.length - 1;
      this.message = {
        text: err.message + (rest > 0 ? ` ${rest} more not ${verb}.` : ""),
        error: true,
      };
      if (err.code === "print_incomplete") await this.check();
    } finally {
      this.busy = false;
      this.onchange();
    }
    return done;
  }

  /** Looks for an operation waiting for the operator (after a failure,
   * and when the app starts), and says what startup recovery did. */
  async check(): Promise<void> {
    try {
      const recovered = await this.api.recoveryReport();
      if (recovered.length > 0)
        this.message = { text: recovered.join(" "), error: false };
      const open = await this.api.openOperations();
      this.unfinished = open.find((o) => o.state === "attention") ?? null;
    } catch (e) {
      this.message = { text: ApiError.from(e).message, error: true };
    }
  }

  /** The operator chose for the unfinished operation; whether it is
   * resolved (the photo may have left Review). */
  async resolve(action: ResolveAction): Promise<boolean> {
    const op = this.unfinished;
    if (this.busy || !op) return false;
    this.busy = true;
    this.message = null;
    try {
      const r = await this.api.resolveOperation(op.operation, action);
      this.unfinished = null;
      this.message = {
        text:
          (action === "finish"
            ? `Sent the remaining copies of ${op.photo_name}` +
              (op.reprint ? "." : "; it moved to Completed.")
            : action === "cancel"
              ? `Cancelled ${op.reprint ? "reprinting" : "printing"} ${op.photo_name}; it is still in ${op.reprint ? "Completed" : "Review"}.`
              : `Marked the ${op.kind} of ${op.photo_name} as fixed.`) +
          (r.consumed.length > 0
            ? ` Already taken by the printer: ${r.consumed.join(", ")}.`
            : ""),
        error: false,
      };
      return true;
    } catch (e) {
      this.message = { text: ApiError.from(e).message, error: true };
      await this.check();
      return false;
    } finally {
      this.busy = false;
      this.onchange();
    }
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
        const taken = undone.consumed.length;
        this.message = {
          text:
            undone.kind === "print"
              ? (undone.reprint
                  ? `Undid reprinting ${name}; its copies were removed from Print.`
                  : `Undid printing ${name}; it is back in ${where}` +
                    (undone.batch_restored.length > 0
                      ? `, with ${plural(undone.batch_restored.length, "other photo")} of its series.`
                      : ".")) +
                (taken > 0
                  ? ` ${plural(taken, "copy was", "copies were")} already taken by the printer and could not be removed: ${undone.consumed.join(", ")}.`
                  : "")
              : `${name} is back in ${where}.`,
          error: false,
        };
      }
      return undone;
    } catch (e) {
      this.message = { text: ApiError.from(e).message, error: true };
      return null;
    } finally {
      this.busy = false;
      this.onchange();
    }
  }
}
