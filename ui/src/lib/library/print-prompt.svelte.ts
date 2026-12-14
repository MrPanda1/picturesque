import type { Target } from "./routing.svelte";

/** What a key in the copies field does. */
export type PromptKey = "print" | "cancel" | "handled" | "type";

/**
 * The question before printing (`confirm_copies`): how many copies, for
 * this print only. It starts from the copy count on the Review screen,
 * which it does not change.
 */
export class PrintPrompt {
  /** The photos to print; `null` while closed. */
  targets = $state<Target[] | null>(null);
  /** What the field shows, as typed. */
  text = $state("");
  max = $state(99);
  /** What the dialog does: a print from Review, or a reprint. */
  verb = $state<"Print" | "Reprint">("Print");
  /** Also reject the rest of each photo's series; offered only when one
   * of the photos is in a series (`rejectOffered`). */
  rejectRest = $state(false);
  rejectOffered = $state(false);

  get open(): boolean {
    return this.targets !== null;
  }

  get title(): string {
    const t = this.targets ?? [];
    return t.length === 1
      ? `${this.verb} ${t[0]!.name}`
      : `${this.verb} ${t.length} photos`;
  }

  /** The count typed; `null` unless it is a whole number from 1 to max. */
  get count(): number | null {
    if (!/^\d+$/.test(this.text.trim())) return null;
    const n = Number(this.text.trim());
    return n >= 1 && n <= this.max ? n : null;
  }

  /** Why the count cannot be printed; `null` when it can. */
  get error(): string | null {
    return this.count === null
      ? `Type a number of copies from 1 to ${this.max}.`
      : null;
  }

  start(
    targets: Target[],
    count: number,
    max: number,
    verb: "Print" | "Reprint" = "Print",
    rejectRest: boolean | null = null,
  ) {
    this.verb = verb;
    this.rejectOffered = rejectRest !== null;
    this.rejectRest = rejectRest ?? false;
    this.max = Math.max(1, max);
    this.text = String(Math.min(Math.max(1, count), this.max));
    this.targets = targets;
  }

  /** Typed text; a number above the maximum becomes the maximum. */
  input(text: string) {
    const n = Number(text.trim());
    this.text =
      /^\d+$/.test(text.trim()) && n > this.max ? String(this.max) : text;
  }

  /** One more or one fewer, within 1 and the maximum. */
  step(delta: number) {
    const from = this.count ?? (delta > 0 ? 0 : 2);
    this.text = String(Math.min(Math.max(1, from + delta), this.max));
  }

  /** What a key pressed in the field does: Enter prints, Esc cancels,
   * the arrows step, R toggles rejecting the rest of the series;
   * anything else is typed into the field. */
  key(key: string): PromptKey {
    if (key === "Enter") return "print";
    if (this.rejectOffered && (key === "r" || key === "R")) {
      this.rejectRest = !this.rejectRest;
      return "handled";
    }
    if (key === "Escape") return "cancel";
    if (key === "ArrowUp" || key === "ArrowDown") {
      this.step(key === "ArrowUp" ? 1 : -1);
      return "handled";
    }
    return "type";
  }

  /** Closes with the photos and the count to print; `null` (still open)
   * while the count is not valid. */
  finish(): { targets: Target[]; copies: number; rejectRest: boolean } | null {
    const copies = this.count;
    if (!this.targets || copies === null) return null;
    const targets = this.targets;
    this.targets = null;
    return {
      targets,
      copies,
      rejectRest: this.rejectOffered && this.rejectRest,
    };
  }

  cancel() {
    this.targets = null;
  }
}
