<script lang="ts">
  import type { Paper } from "./paper.svelte";
  import type { PrintPrompt } from "./print-prompt.svelte";

  interface Props {
    prompt: PrintPrompt;
    /** Prints the photos with the count chosen. */
    onprint: () => void;
    /** Warns when the copies would run past the paper left. */
    paper?: Paper;
  }

  let { prompt, onprint, paper }: Props = $props();

  const needed = $derived(
    (prompt.count ?? 0) * Math.max(1, prompt.targets?.length ?? 1),
  );
  const left = $derived(paper?.status?.left ?? null);

  let dialog: HTMLDivElement | undefined = $state();
  let field: HTMLInputElement | undefined = $state();

  // Typing replaces the count shown.
  $effect(() => {
    field?.focus();
    field?.select();
  });

  function oninput(e: Event & { currentTarget: HTMLInputElement }) {
    prompt.input(e.currentTarget.value);
    e.currentTarget.value = prompt.text;
  }

  function onkeydown(e: KeyboardEvent) {
    // Keep the keys from the loupe, compare and grid behind.
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      prompt.cancel();
      return;
    }
    if (e.target !== field) return;
    const used = prompt.key(e.key);
    if (used === "print") onprint();
    if (used !== "type") e.preventDefault();
  }

  /** A key while the focus is outside the dialog (after a click on the
   * backdrop) goes to the field, never to the shortcuts behind. */
  function onkeydowncapture(e: KeyboardEvent) {
    if (e.target instanceof Node && dialog?.contains(e.target)) return;
    e.stopImmediatePropagation();
    e.preventDefault();
    field?.focus();
    if (e.key === "Escape") prompt.cancel();
  }

  function step(e: Event, delta: number) {
    prompt.step(delta);
    field?.focus();
    field?.select();
    e.preventDefault();
  }
</script>

<svelte:window {onkeydowncapture} />

<div class="backdrop">
  <div
    class="confirm card"
    role="dialog"
    aria-modal="true"
    aria-labelledby="print-prompt-title"
    data-testid="print-prompt"
    tabindex="-1"
    bind:this={dialog}
    {onkeydown}
  >
    <h2 id="print-prompt-title" data-testid="print-prompt-title">
      {prompt.title}
    </h2>
    <label class="label" for="print-prompt-count">How many copies?</label>
    <div class="count">
      <button
        class="step"
        aria-label="Fewer copies"
        disabled={prompt.count !== null && prompt.count <= 1}
        onclick={(e) => step(e, -1)}>−</button
      >
      <input
        id="print-prompt-count"
        type="text"
        inputmode="numeric"
        autocomplete="off"
        value={prompt.text}
        {oninput}
        aria-invalid={prompt.error !== null}
        aria-describedby="print-prompt-hint"
        bind:this={field}
        data-testid="print-prompt-count"
      />
      <button
        class="step"
        aria-label="More copies"
        disabled={prompt.count !== null && prompt.count >= prompt.max}
        onclick={(e) => step(e, 1)}>+</button
      >
    </div>
    <p
      id="print-prompt-hint"
      class:error-text={prompt.error !== null}
      class:muted={prompt.error === null}
      data-testid="print-prompt-hint"
    >
      {prompt.error ??
        `↑ ↓ change it, or type a number. Enter ${prompt.verb === "Print" ? "prints" : "reprints"}.`}
    </p>
    {#if left !== null && paper?.runsOut(needed)}
      <p class="warn-text" role="status" data-testid="print-prompt-paper">
        {left <= 0
          ? "The printer may be out of paper or ink."
          : `Only ${left} ${left === 1 ? "print" : "prints"} left before the printer needs new paper and ink.`}
        It still prints; change the paper if it stops.
      </p>
    {/if}
    {#if prompt.rejectOffered}
      <label class="inline reject-rest">
        <input
          type="checkbox"
          bind:checked={prompt.rejectRest}
          onchange={() => field?.focus()}
          data-testid="print-prompt-reject-rest"
        />
        Reject the other photos of the series <kbd>R</kbd>
      </label>
    {/if}
    <div class="buttons">
      <button class="big" onclick={() => prompt.cancel()}
        >Cancel <kbd>Esc</kbd></button
      >
      <button
        class="big print"
        disabled={prompt.count === null}
        onclick={onprint}
        data-testid="print-prompt-yes"
        >{prompt.count === null
          ? prompt.verb
          : `${prompt.verb} ${prompt.count} ${prompt.count === 1 ? "copy" : "copies"}`}
        <kbd>Enter</kbd></button
      >
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.5);
  }

  .confirm {
    min-width: 22rem;
    max-width: 32rem;
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
  }

  h2 {
    font-size: 1.25rem;
    overflow-wrap: anywhere;
  }

  p {
    margin: 0;
  }

  .label {
    font-size: 1.05rem;
  }

  .count {
    display: flex;
    align-items: stretch;
    gap: 0.5rem;
  }

  .count input {
    width: 7rem;
    min-height: 3.5rem;
    font-size: 2rem;
    font-weight: 600;
    text-align: center;
  }

  .count input[aria-invalid="true"] {
    border-color: var(--danger);
  }

  .step {
    min-width: 3.5rem;
    min-height: 3.5rem;
    font-size: 1.8rem;
    line-height: 1;
  }

  .warn-text {
    color: var(--warn);
    font-weight: 600;
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 0.6rem;
  }

  .big {
    min-height: 3rem;
    font-size: 1.05rem;
    font-weight: 600;
  }

  .print {
    background: #1f7a44;
    border-color: #1f7a44;
    color: #fff;
  }

  .print:hover:not(:disabled) {
    background: #18643a;
  }

  kbd {
    font: inherit;
    font-size: 0.75rem;
    font-weight: 400;
    opacity: 0.8;
    margin-left: 0.3rem;
  }
</style>
