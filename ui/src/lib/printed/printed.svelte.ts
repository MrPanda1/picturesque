/* eslint-disable svelte/prefer-svelte-reactivity -- the Dates here are values computed and thrown away, never mutated or watched. */
import { ApiError, type PrintedPage, type PrintedPhoto } from "../api";

/** The backend call the Printed tab needs (injectable for tests). */
export interface PrintedApi {
  printedPhotos(since: string): Promise<PrintedPage>;
}

/** The local midnight starting the day of `at`, as UTC ISO 8601 (the
 * journal's times compare as text, so the form must match it). */
export function localMidnight(at: Date): string {
  const day = new Date(at.getFullYear(), at.getMonth(), at.getDate());
  return day.toISOString().replace(/\.\d{3}Z$/, "Z");
}

/** Prints of one local day, newest first. */
export interface Day {
  /** `Today`, `Yesterday`, or the date. */
  label: string;
  photos: PrintedPhoto[];
}

/** The heading of the local day of `at`, seen on `now`. */
export function dayLabel(at: Date, now: Date): string {
  const days = Math.round(
    (new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime() -
      new Date(at.getFullYear(), at.getMonth(), at.getDate()).getTime()) /
      86_400_000,
  );
  if (days === 0) return "Today";
  if (days === 1) return "Yesterday";
  return at.toLocaleDateString(undefined, {
    weekday: "long",
    day: "numeric",
    month: "long",
    year: at.getFullYear() === now.getFullYear() ? undefined : "numeric",
  });
}

/** `photos` (newest first) grouped by local day. */
export function byDay(photos: PrintedPhoto[], now: Date): Day[] {
  const days: Day[] = [];
  for (const p of photos) {
    const label = dayLabel(new Date(p.printed_at), now);
    const last = days.at(-1);
    if (last?.label === label) last.photos.push(p);
    else days.push({ label, photos: [p] });
  }
  return days;
}

/** The local time of a print, as `14:05`. */
export function printedTime(at: string): string {
  return new Date(at).toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
  });
}

/**
 * The Printed tab's list: today's prints and reprints, and earlier days
 * one at a time with Show more.
 */
export class Printed {
  photos = $state<PrintedPhoto[]>([]);
  /** When the newest earlier print was made. */
  older = $state<string | null>(null);
  error = $state<string | null>(null);
  loaded = $state(false);
  /** The first day shown, as UTC ISO 8601; `null` for today. */
  private since: string | null = null;
  /** The local midnight of the last load's day. */
  private day: string | null = null;

  constructor(
    private readonly api: PrintedApi,
    private readonly now: () => Date = () => new Date(),
  ) {}

  days(): Day[] {
    return byDay(this.photos, this.now());
  }

  /** Loads the days shown again. */
  async load(): Promise<void> {
    const today = localMidnight(this.now());
    try {
      const page = await this.api.printedPhotos(this.since ?? today);
      this.day = today;
      this.photos = page.photos;
      this.older = page.older;
      this.error = null;
    } catch (e) {
      this.error = ApiError.from(e).message;
    } finally {
      this.loaded = true;
    }
  }

  /** Loads again once the local date has changed since the last load,
   * so Today and Yesterday stay right past midnight. */
  async newDay(): Promise<void> {
    if (this.day !== null && this.day !== localMidnight(this.now()))
      await this.load();
  }

  /** Shows the day of the newest earlier print too. */
  async more(): Promise<void> {
    if (!this.older) return;
    this.since = localMidnight(new Date(this.older));
    await this.load();
  }
}
