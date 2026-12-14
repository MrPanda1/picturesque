<script lang="ts">
  import * as api from "../api";
  import type { PrintedPhoto } from "../api";
  import type { Copies } from "../library/copies.svelte";
  import type { Paper } from "../library/paper.svelte";
  import PaperButton from "../library/PaperButton.svelte";
  import PrintDialog from "../library/PrintDialog.svelte";
  import { PrintPrompt } from "../library/print-prompt.svelte";
  import type { Routing } from "../library/routing.svelte";
  import RoutingNotices from "../library/RoutingNotices.svelte";
  import { Printed, printedTime } from "./printed.svelte";

  interface Props {
    routing: Routing;
    /** The copy count of the Review screen, used when not asking. */
    copies: Copies;
    /** Ask how many copies before reprinting. */
    confirmCopies?: boolean;
    /** Whether the tab is on screen; the list loads each time it is shown,
     * and again when the date changes while it is. */
    visible: boolean;
    /** Why Reprint cannot be used (a folder is not set); `null` when it can. */
    reprintBlocked?: string | null;
    printed?: Printed;
    /** Prints left in the paper pack. */
    paper?: Paper;
  }

  let {
    routing,
    copies,
    confirmCopies = true,
    visible,
    reprintBlocked = null,
    printed = new Printed(api),
    paper,
  }: Props = $props();

  /** A day's totals, as listed. */
  function totals(photos: PrintedPhoto[]): string {
    const n = photos.reduce((sum, p) => sum + p.copies, 0);
    return `${photos.length} ${photos.length === 1 ? "photo" : "photos"} · ${n} ${copyWord(n)}`;
  }

  // While shown, a cheap check each minute reloads once the date changes.
  $effect(() => {
    if (!visible) return;
    void printed.load();
    const timer = setInterval(() => void printed.newDay(), 60_000);
    return () => clearInterval(timer);
  });

  const prompt = new PrintPrompt();

  async function reprint(p: PrintedPhoto) {
    if (routing.busy) return;
    const target = { id: p.operation, name: p.photo_name };
    if (confirmCopies)
      prompt.start([target], copies.count, copies.max, "Reprint");
    else await send(p.operation, p.photo_name, copies.count);
  }

  async function asked() {
    const answer = prompt.finish();
    const t = answer?.targets[0];
    if (answer && t) await send(t.id, t.name, answer.copies);
  }

  async function send(operation: number, name: string, n: number) {
    await routing.reprint({ operation, name }, n);
    await printed.load();
  }

  async function undo() {
    await routing.undo();
    await printed.load();
  }

  async function resolve(action: api.ResolveAction) {
    await routing.resolve(action);
    await printed.load();
  }

  /** U undoes the last action here too. */
  function onkeydown(e: KeyboardEvent) {
    const target = e.target instanceof Element ? e.target : null;
    if (
      !visible ||
      e.defaultPrevented ||
      prompt.open ||
      routing.unfinished ||
      e.ctrlKey ||
      e.metaKey ||
      e.altKey ||
      target?.closest("input, select, textarea, [contenteditable]")
    )
      return;
    if (e.key.toLowerCase() === "u") {
      e.preventDefault();
      void undo();
    }
  }

  const copyWord = (n: number) => (n === 1 ? "copy" : "copies");
</script>

<svelte:window {onkeydown} />

<section class="printed" aria-label="Printed" data-testid="printed-view">
  <div class="head">
    <div class="title">
      <h2>Printed</h2>
      {#if paper}<PaperButton {paper} />{/if}
    </div>
    <p class="muted">
      Photos sent to Print, newest first. Reprint sends more copies from the
      Completed folder; the photo stays there. U undoes the last action.
    </p>
  </div>
  {#if printed.error}
    <p class="error-text" role="alert">{printed.error}</p>
  {:else if printed.loaded && printed.photos.length === 0}
    <p class="muted" data-testid="printed-empty">Nothing printed today.</p>
  {/if}
  {#each printed.days() as day (day.label)}
    <h3 class="day" data-testid="printed-day">
      {day.label}
      <span class="muted total" data-testid="printed-day-total"
        >{totals(day.photos)}</span
      >
    </h3>
    <ul class="rows">
      {#each day.photos as p (p.operation)}
        <li class="row" data-testid="printed-row">
          <img
            loading="lazy"
            alt={p.photo_name}
            src={api.printedImageUrl(p.operation, "grid", p.version)}
          />
          <div class="info">
            <span class="name">{p.photo_name}</span>
            <span class="muted"
              >{printedTime(p.printed_at)} · {p.copies}
              {copyWord(p.copies)}</span
            >
            {#if p.reprint}
              <span class="badge" data-testid="reprint-badge">Reprint</span>
            {/if}
          </div>
          <span
            title={!p.in_completed
              ? "No longer in Completed"
              : (reprintBlocked ?? "Send more copies of this photo")}
          >
            <button
              class="reprint"
              disabled={routing.busy ||
                !p.in_completed ||
                reprintBlocked !== null}
              onclick={() => void reprint(p)}
              data-testid="reprint">Reprint</button
            >
          </span>
        </li>
      {/each}
    </ul>
  {/each}
  {#if printed.older}
    <button
      class="more"
      onclick={() => void printed.more()}
      data-testid="printed-more">Show more</button
    >
  {/if}
</section>
{#if visible}
  <RoutingNotices {routing} onresolve={(a) => void resolve(a)} />
{/if}
{#if prompt.open}
  <PrintDialog {prompt} {paper} onprint={() => void asked()} />
{/if}

<style>
  .printed {
    max-width: 52rem;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding-bottom: 4rem;
  }

  .head p {
    margin: 0.3rem 0 0;
  }

  .day {
    margin: 0.8rem 0 0;
    font-size: 1rem;
  }

  .total {
    margin-left: 0.5rem;
    font-weight: 400;
    font-size: 0.9rem;
  }

  .title {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }

  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.5rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }

  img {
    width: 6rem;
    height: 4.5rem;
    object-fit: contain;
    background: var(--surface-2);
    border-radius: 4px;
    flex-shrink: 0;
  }

  .info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  .name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .badge {
    align-self: flex-start;
    padding: 0 0.5rem;
    border-radius: 999px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    font-size: 0.8rem;
  }

  .reprint {
    min-height: 44px;
    min-width: 7rem;
    padding: 0.5rem 1.2rem;
    font-size: 1.05rem;
    font-weight: 600;
    background: #1f7a44;
    border-color: #1f7a44;
    color: #fff;
  }

  .reprint:hover:not(:disabled) {
    background: #18643a;
    border-color: #18643a;
  }

  .more {
    align-self: flex-start;
    min-height: 44px;
    margin-top: 0.6rem;
  }
</style>
