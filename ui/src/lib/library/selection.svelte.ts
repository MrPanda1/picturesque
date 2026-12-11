import { SvelteSet } from "svelte/reactivity";

/**
 * Which photos are selected, by position in the timeline list. Click selects
 * one, Shift extends a range from the anchor, Ctrl/Cmd toggles. Space
 * toggles the focused photo; after that, arrows move the focus without
 * changing the selection, so arrows and Space build one. A click or
 * Escape ends this.
 */
export class Selection {
  /** Selected list indices. */
  readonly selected = new SvelteSet<number>();
  /** The photo keyboard actions apply to (and ranges extend from). */
  focus = $state<number | null>(null);
  private anchor: number | null = null;
  /** Space was used: arrows move the focus only. */
  private marking = false;

  has(index: number): boolean {
    return this.selected.has(index);
  }

  get size(): number {
    return this.selected.size;
  }

  click(index: number, mods: { shift?: boolean; toggle?: boolean } = {}): void {
    if (mods.shift && this.anchor !== null) {
      const [a, b] =
        this.anchor < index ? [this.anchor, index] : [index, this.anchor];
      if (!mods.toggle) this.selected.clear();
      for (let i = a; i <= b; i++) this.selected.add(i);
    } else if (mods.toggle) {
      if (this.selected.has(index)) this.selected.delete(index);
      else this.selected.add(index);
      this.anchor = index;
    } else {
      this.marking = false;
      this.selected.clear();
      this.selected.add(index);
      this.anchor = index;
    }
    this.focus = index;
  }

  /** Space: adds the focused photo to the selection, or removes it. */
  toggleFocus(): void {
    if (this.focus === null) return;
    // The first Space keeps a photo selected by a click or an arrow.
    const only = this.selected.size === 1 && this.selected.has(this.focus);
    if (this.marking || !only) this.click(this.focus, { toggle: true });
    this.marking = true;
  }

  /** Moves the focus (and a single selection) to `index`, within [0, count). */
  moveTo(index: number, count: number, extend = false): void {
    if (count === 0) return;
    const clamped = Math.max(0, Math.min(count - 1, index));
    if (this.marking && !extend) this.focus = clamped;
    else this.click(clamped, { shift: extend });
  }

  /**
   * Follows the photos to their new indices after the list changed
   * (`reindex` from `LibraryStore.refresh`). Selected photos that are
   * gone are dropped; a focus whose photo is gone stays at its index, so
   * the next photo takes its place.
   */
  remap(reindex: (oldIndex: number) => number | null, count: number): void {
    const selected = [...this.selected]
      .map(reindex)
      .filter((i): i is number => i !== null);
    this.selected.clear();
    for (const i of selected) this.selected.add(i);
    if (this.anchor !== null) this.anchor = reindex(this.anchor);
    if (this.focus !== null) {
      const focus = reindex(this.focus) ?? Math.min(this.focus, count - 1);
      this.focus = focus < 0 ? null : focus;
    }
  }

  clear(): void {
    this.selected.clear();
    this.focus = null;
    this.anchor = null;
    this.marking = false;
  }
}
