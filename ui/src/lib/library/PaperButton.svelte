<script lang="ts">
  import type { Paper } from "./paper.svelte";

  interface Props {
    paper: Paper;
  }

  let { paper }: Props = $props();

  let editing = $state(false);
  let text = $state("");
  let field: HTMLInputElement | undefined = $state();

  const left = $derived(paper.status?.left ?? null);
  const perPack = $derived(paper.status?.per_pack ?? 150);
  const label = $derived(
    left === null
      ? "Paper"
      : left <= 0
        ? "Out of paper"
        : `${left} ${left === 1 ? "print" : "prints"} left`,
  );
  const typed = $derived(
    /^\d+$/.test(text.trim()) && Number(text) <= 9999 ? Number(text) : null,
  );

  function open(e: Event) {
    (e.currentTarget as HTMLElement).blur();
    text = String(Math.max(0, left ?? perPack));
    editing = true;
  }

  $effect(() => {
    field?.focus();
    field?.select();
  });

  async function save(n: number | null) {
    if (n === null) return;
    if (await paper.set(n)) editing = false;
  }

  let editor: HTMLDivElement | undefined = $state();

  /** A key while the focus left the editor (a click on the backdrop) goes
   * to the field, never to the shortcuts behind. */
  function onkeydowncapture(e: KeyboardEvent) {
    if (!editing) return;
    if (e.target instanceof Node && editor?.contains(e.target)) return;
    e.stopImmediatePropagation();
    e.preventDefault();
    field?.focus();
    if (e.key === "Escape") editing = false;
  }

  function onkeydown(e: KeyboardEvent) {
    // Keep the keys from the shortcuts behind.
    e.stopPropagation();
    if (e.key === "Escape") editing = false;
    else if (e.key === "Enter") void save(typed);
    else return;
    e.preventDefault();
  }
</script>

<svelte:window {onkeydowncapture} />

<span
  title={left !== null && left <= 0
    ? "Put in new paper and ink, then press here"
    : "Prints left before the printer needs new paper and ink; press to correct it"}
>
  <button class="paper {paper.level}" onclick={open} data-testid="paper-left"
    >{label}</button
  >
</span>

{#if editing}
  <div class="backdrop">
    <div
      class="card editor"
      role="dialog"
      aria-modal="true"
      aria-labelledby="paper-title"
      tabindex="-1"
      bind:this={editor}
      {onkeydown}
      data-testid="paper-editor"
    >
      <h2 id="paper-title">Paper and ink</h2>
      <label class="label" for="paper-count"
        >How many prints are left in the printer?</label
      >
      <input
        id="paper-count"
        type="text"
        inputmode="numeric"
        autocomplete="off"
        bind:value={text}
        bind:this={field}
        aria-invalid={typed === null}
        data-testid="paper-count"
      />
      {#if typed === null}<p class="error-text">
          Type a number from 0 to 9999.
        </p>{/if}
      {#if paper.error}<p class="error-text">{paper.error}</p>{/if}
      <div class="buttons">
        <button class="big" onclick={() => (editing = false)}
          >Cancel <kbd>Esc</kbd></button
        >
        <button
          class="big"
          onclick={() => void save(perPack)}
          data-testid="paper-new-pack">New paper ({perPack})</button
        >
        <button
          class="big primary"
          disabled={typed === null}
          onclick={() => void save(typed)}
          data-testid="paper-save">Save <kbd>Enter</kbd></button
        >
      </div>
    </div>
  </div>
{/if}

<style>
  .paper {
    min-height: 3rem;
    padding: 0.5rem 1rem;
    font-size: 1.05rem;
    font-weight: 600;
  }

  .paper.low {
    background: var(--warn);
    border-color: var(--warn);
    color: #fff;
  }

  .paper.out {
    background: var(--danger);
    border-color: var(--danger);
    color: #fff;
  }

  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.5);
  }

  .editor {
    min-width: 22rem;
    max-width: 32rem;
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
  }

  h2 {
    font-size: 1.25rem;
  }

  p {
    margin: 0;
  }

  input {
    width: 8rem;
    min-height: 3.5rem;
    font-size: 2rem;
    font-weight: 600;
    text-align: center;
  }

  input[aria-invalid="true"] {
    border-color: var(--danger);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 0.6rem;
  }

  .big {
    min-height: 3rem;
    font-size: 1.05rem;
    font-weight: 600;
  }

  .primary {
    background: #1f7a44;
    border-color: #1f7a44;
    color: #fff;
  }

  kbd {
    font: inherit;
    font-size: 0.75rem;
    font-weight: 400;
    opacity: 0.8;
    margin-left: 0.3rem;
  }
</style>
