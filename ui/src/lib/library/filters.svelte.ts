import { SvelteSet } from "svelte/reactivity";
import type { CameraKey, PhotoQuery, PhotoSort } from "../api";

/** An active filter shown as a removable chip. */
export interface Chip {
  label: string;
  clear: () => void;
}

const STORAGE_KEY = "picturesque.library.filters";
/** Oldest first, so photos arriving during review land after the one
 * shown and never move it (SRD §4.3). */
const DEFAULT_SORT: PhotoSort = "captured_asc";
/** A technical score that can be filtered on. */
export type Score = "sharpness" | "exposure" | "noise";

export const SCORE_LABELS: Record<Score, string> = {
  sharpness: "Sharpness",
  exposure: "Exposure",
  noise: "Low noise",
};

interface Saved {
  from: string;
  to: string;
  camera: CameraKey | null;
  lens: string | null;
  minScores: Record<Score, number>;
  bestOnly: boolean;
  stacked: boolean;
  sort: PhotoSort;
}

const NO_SCORES: Record<Score, number> = {
  sharpness: 0,
  exposure: 0,
  noise: 0,
};

/** The library's filters. Kept for the session (sessionStorage). */
export class Filters {
  from = $state("");
  to = $state("");
  camera = $state<CameraKey | null>(null);
  cameraLabel = $state("");
  lens = $state<string | null>(null);
  /** Minimum technical scores, 0–1 (0: any). */
  minScores = $state<Record<Score, number>>({ ...NO_SCORES });
  /** Hide series members other than the best photo. */
  bestOnly = $state(false);
  /** Timeline order. Not a filter: kept by `clear`. */
  sort = $state<PhotoSort>(DEFAULT_SORT);
  /** Show each series as its best photo. Not a filter: kept by `clear`. */
  stacked = $state(false);
  /** Stacked series shown in full; not saved. */
  readonly expanded = new SvelteSet<number>();

  constructor(
    private readonly storage: Pick<
      Storage,
      "getItem" | "setItem"
    > | null = sessionStorageOrNull(),
  ) {
    try {
      const saved = JSON.parse(
        this.storage?.getItem(STORAGE_KEY) ?? "null",
      ) as Partial<Saved> | null;
      if (saved) {
        this.from = saved.from ?? "";
        this.to = saved.to ?? "";
        this.camera = saved.camera ?? null;
        this.lens = saved.lens ?? null;
        this.minScores = { ...NO_SCORES, ...saved.minScores };
        this.bestOnly = saved.bestOnly ?? false;
        this.stacked = saved.stacked ?? false;
        this.sort = saved.sort ?? DEFAULT_SORT;
      }
    } catch {
      // Unreadable saved filters: start without filters.
    }
  }

  /** The filters as a `query_photos` query (without paging). */
  toQuery(): PhotoQuery {
    const q: PhotoQuery = { sort: this.sort };
    if (this.from) q.from = this.from;
    if (this.to) q.to = this.to;
    if (this.camera) q.camera = { ...this.camera };
    if (this.lens) q.lens = this.lens;
    if (this.minScores.sharpness > 0)
      q.min_sharpness = this.minScores.sharpness;
    if (this.minScores.exposure > 0) q.min_exposure = this.minScores.exposure;
    if (this.minScores.noise > 0) q.min_noise = this.minScores.noise;
    if (this.bestOnly) q.best_only = true;
    if (this.stacked) {
      q.collapse_series = true;
      if (this.expanded.size > 0)
        q.expanded_series = [...this.expanded].sort((a, b) => a - b);
    }
    return q;
  }

  get active(): boolean {
    return this.chips.length > 0;
  }

  get chips(): Chip[] {
    const chips: Chip[] = [];
    if (this.from || this.to) {
      const label =
        this.from && this.to
          ? `${this.from} – ${this.to}`
          : this.from
            ? `From ${this.from}`
            : `Until ${this.to}`;
      chips.push({ label, clear: () => ((this.from = ""), (this.to = "")) });
    }
    if (this.camera)
      chips.push({
        label: this.cameraLabel || this.camera.model,
        clear: () => (this.camera = null),
      });
    if (this.lens)
      chips.push({ label: this.lens, clear: () => (this.lens = null) });
    for (const score of Object.keys(SCORE_LABELS) as Score[]) {
      const min = this.minScores[score];
      if (min > 0)
        chips.push({
          label: `${SCORE_LABELS[score]} ≥ ${Math.round(min * 100)}%`,
          clear: () => (this.minScores = { ...this.minScores, [score]: 0 }),
        });
    }
    if (this.bestOnly)
      chips.push({ label: "Best only", clear: () => (this.bestOnly = false) });
    return chips;
  }

  /** Expands a stacked series, or stacks it again. */
  toggleExpanded(seriesId: number): void {
    if (!this.expanded.delete(seriesId)) this.expanded.add(seriesId);
  }

  clear(): void {
    this.from = "";
    this.to = "";
    this.camera = null;
    this.lens = null;
    this.minScores = { ...NO_SCORES };
    this.bestOnly = false;
  }

  /** Saves the filters for the rest of the session. */
  save(): void {
    const saved: Saved = {
      from: this.from,
      to: this.to,
      camera: this.camera,
      lens: this.lens,
      minScores: this.minScores,
      bestOnly: this.bestOnly,
      stacked: this.stacked,
      sort: this.sort,
    };
    try {
      this.storage?.setItem(STORAGE_KEY, JSON.stringify(saved));
    } catch {
      // Storage may be unavailable (private mode); filters still work.
    }
  }
}

function sessionStorageOrNull(): Storage | null {
  try {
    return typeof sessionStorage === "undefined" ? null : sessionStorage;
  } catch {
    return null;
  }
}
