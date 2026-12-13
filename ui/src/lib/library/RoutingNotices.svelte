<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import type { ResolveAction } from "../api";
  import type { Routing } from "./routing.svelte";

  interface Props {
    routing: Routing;
    /** The operator chose for the unfinished operation. */
    onresolve: (action: ResolveAction) => void;
  }

  let { routing, onresolve }: Props = $props();

  /** "print" or "reprint", and where its original is meanwhile. */
  const verb = $derived(routing.unfinished?.reprint ? "reprint" : "print");
  const held = $derived(routing.unfinished?.reprint ? "Completed" : "Review");
</script>

<!-- The outcome of Print, Reject, Reprint and Undo, and the dialogs for
     an operation waiting for the operator (Review and Printed tabs). -->
{#if routing.message}
  <p
    class="toast"
    class:error-text={routing.message.error}
    role={routing.message.error ? "alert" : "status"}
    data-testid="routing-message"
  >
    {routing.message.text}
    <button
      class="small"
      aria-label="Dismiss"
      onclick={() => (routing.message = null)}><Icon name="x-mark" /></button
    >
  </p>
{/if}
{#if routing.unfinished?.kind === "print"}
  <div class="backdrop">
    <div
      class="confirm card"
      role="alertdialog"
      aria-modal="true"
      aria-label="Unfinished {verb}"
      data-testid="print-unfinished"
      tabindex="-1"
      onkeydown={(e) => e.stopPropagation()}
    >
      <p>
        {routing.unfinished.reprint ? "Reprinting" : "Printing"}
        {routing.unfinished.photo_name} stopped: {routing.unfinished.delivered}
        of {routing.unfinished.copies} copies reached the Print folder.
      </p>
      {#if routing.unfinished.error}
        <p class="muted">{routing.unfinished.error}</p>
      {/if}
      <p class="muted">
        {#if routing.unfinished.reprint}
          Send the remaining copies, or cancel: our copies still in Print are
          removed. The photo stays in Completed either way.
        {:else}
          Send the remaining copies and move the photo to Completed, or cancel:
          our copies still in Print are removed and the photo stays in {held}.
        {/if}
      </p>
      <div class="buttons">
        <button
          disabled={routing.busy}
          onclick={() => onresolve("cancel")}
          data-testid="print-cancel">Cancel {verb}</button
        >
        <!-- svelte-ignore a11y_autofocus -->
        <button
          class="primary"
          autofocus
          disabled={routing.busy}
          onclick={() => onresolve("finish")}
          data-testid="print-finish">Send the remaining</button
        >
      </div>
    </div>
  </div>
{:else if routing.unfinished}
  <div class="backdrop">
    <div
      class="confirm card"
      role="alertdialog"
      aria-modal="true"
      aria-label="Unfinished {routing.unfinished.kind}"
      data-testid="operation-unfinished"
      tabindex="-1"
      onkeydown={(e) => e.stopPropagation()}
    >
      <p>
        The {routing.unfinished.kind} of {routing.unfinished.photo_name} needs your
        attention.
      </p>
      {#if routing.unfinished.error}
        <p class="muted">{routing.unfinished.error}</p>
      {/if}
      <p class="muted">
        Print, Reject and Undo wait until its files are back together and you
        confirm.
      </p>
      <div class="buttons">
        <!-- svelte-ignore a11y_autofocus -->
        <button
          class="primary"
          autofocus
          disabled={routing.busy}
          onclick={() => onresolve("dismiss")}
          data-testid="operation-dismiss">I've fixed it</button
        >
      </div>
    </div>
  </div>
{/if}

<style>
  .toast {
    position: fixed;
    bottom: calc(var(--action-bar, 0rem) + 0.8rem);
    left: 50%;
    transform: translateX(-50%);
    z-index: 60;
    max-width: min(40rem, 90vw);
    display: flex;
    align-items: center;
    gap: 0.8rem;
    margin: 0;
    padding: 0.45rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
    font-size: 0.9rem;
  }

  .small {
    height: 2rem;
    padding: 0.2rem 0.7rem;
    font-size: 0.85rem;
  }

  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    background: rgb(0 0 0 / 0.5);
  }

  .confirm {
    min-width: 20rem;
    max-width: 32rem;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }

  .confirm p {
    margin: 0;
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
