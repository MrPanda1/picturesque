<script lang="ts">
  import type { Copies } from "./copies.svelte";
  import type { Paper } from "./paper.svelte";
  import PaperButton from "./PaperButton.svelte";

  interface Props {
    copies: Copies;
    /** How many photos Print and Reject apply to (as the keys). */
    targets: number;
    /** Why Print cannot be used (a folder is not set); `null` when it can. */
    printBlocked?: string | null;
    /** Why Reject cannot be used; `null` when it can. */
    rejectBlocked?: string | null;
    /** An action is running. */
    busy?: boolean;
    onprint: () => void;
    onreject: () => void;
    onundo: () => void;
    /** Prints left in the paper pack; not shown without it. */
    paper?: Paper;
  }

  let {
    copies,
    targets,
    printBlocked = null,
    rejectBlocked = null,
    busy = false,
    onprint,
    onreject,
    onundo,
    paper,
  }: Props = $props();

  const copyWord = (n: number) => (n === 1 ? "copy" : "copies");
  const noPhoto = $derived(targets === 0 ? "Select a photo first." : null);
  const printWhy = $derived(printBlocked ?? noPhoto);
  const rejectWhy = $derived(rejectBlocked ?? noPhoto);
  const printLabel = $derived(
    targets > 1
      ? `Print ${copies.count} ${copyWord(copies.count)} each (${targets} photos)`
      : `Print ${copies.count} ${copyWord(copies.count)}`,
  );
  const rejectLabel = $derived(
    targets > 1 ? `Reject ${targets} photos` : "Reject",
  );

  /** Runs a button's action and gives the keyboard back to the shortcuts,
   * so Space or Enter next do not press the button again. */
  function act(e: Event, action: () => void) {
    (e.currentTarget as HTMLElement).blur();
    action();
  }
</script>

<div
  class="actions"
  role="toolbar"
  aria-label="Print and reject"
  data-testid="action-bar"
>
  <div class="copies" role="group" aria-label="Copies to print">
    <button
      class="step"
      aria-label="Fewer copies"
      title="One copy fewer (−)"
      disabled={copies.count <= 1}
      onclick={(e) => act(e, () => copies.set(copies.count - 1))}
      data-testid="copies-less">−</button
    >
    <span
      class="count"
      title="Copies Print sends; + and − change it, 1–9 set it"
      >Copies: <strong data-testid="copy-count">{copies.count}</strong></span
    >
    <button
      class="step"
      aria-label="More copies"
      title="One more copy (+)"
      disabled={copies.count >= copies.max}
      onclick={(e) => act(e, () => copies.set(copies.count + 1))}
      data-testid="copies-more">+</button
    >
  </div>
  {#if paper}<PaperButton {paper} />{/if}
  <span class="spacer"></span>
  <span title={busy ? "Working…" : (printWhy ?? "Print (P)")}>
    <button
      class="big print"
      disabled={busy || printWhy !== null}
      onclick={(e) => act(e, onprint)}
      data-testid="action-print">{printLabel}<kbd>P</kbd></button
    >
  </span>
  <span title={busy ? "Working…" : (rejectWhy ?? "Reject (X)")}>
    <button
      class="big reject"
      disabled={busy || rejectWhy !== null}
      onclick={(e) => act(e, onreject)}
      data-testid="action-reject">{rejectLabel}<kbd>X</kbd></button
    >
  </span>
  <span title={busy ? "Working…" : "Undo the last print or reject (U)"}>
    <button
      class="big"
      disabled={busy}
      onclick={(e) => act(e, onundo)}
      data-testid="action-undo">Undo<kbd>U</kbd></button
    >
  </span>
</div>

<style>
  .actions {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 11;
    height: var(--action-bar);
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0 1.5rem;
    background: var(--surface);
    border-top: 1px solid var(--border);
    color: var(--fg);
  }

  .copies {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }

  .count {
    font-size: 1.15rem;
    min-width: 7.5rem;
    text-align: center;
  }

  .count strong {
    font-size: 1.5rem;
  }

  .step {
    width: 3rem;
    min-height: 3rem;
    font-size: 1.6rem;
    line-height: 1;
    padding: 0;
  }

  .spacer {
    flex: 1;
  }

  .big {
    min-height: 3rem;
    padding: 0.5rem 1.2rem;
    font-size: 1.1rem;
    font-weight: 600;
  }

  .print {
    background: #1f7a44;
    border-color: #1f7a44;
    color: #fff;
  }

  .print:hover:not(:disabled) {
    background: #18643a;
    border-color: #18643a;
  }

  .reject {
    background: #b3261e;
    border-color: #b3261e;
    color: #fff;
  }

  .reject:hover:not(:disabled) {
    background: #921f19;
    border-color: #921f19;
  }

  kbd {
    font: inherit;
    font-size: 0.75rem;
    font-weight: 400;
    margin-left: 0.5rem;
    padding: 0 0.3rem;
    border: 1px solid currentColor;
    border-radius: 4px;
    opacity: 0.85;
  }

  @media (max-width: 760px) {
    .actions {
      gap: 0.4rem;
      padding: 0 0.6rem;
    }

    kbd {
      display: none;
    }
  }
</style>
