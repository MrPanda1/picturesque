<script lang="ts">
  import { ApiError, type PrintDay } from "../api";

  interface Props {
    /** Prints per local day since a UTC time (injectable for tests). */
    load: (since: string) => Promise<PrintDay[]>;
    /** Whether the view is on screen; it reloads each time it is shown. */
    visible: boolean;
  }

  let { load, visible }: Props = $props();
  let days = $state<PrintDay[] | null>(null);
  let error = $state<string | null>(null);

  /** Days listed, today included. */
  const SHOWN = 30;

  $effect(() => {
    if (!visible) return;
    // Local midnight SHOWN - 1 days back.
    const now = new Date(Date.now());
    const from = new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate() - (SHOWN - 1),
    );
    load(from.toISOString().replace(/\.\d{3}Z$/, "Z"))
      .then((d) => {
        days = d;
        error = null;
      })
      .catch((e: unknown) => (error = ApiError.from(e).message));
  });

  const most = $derived(Math.max(1, ...(days ?? []).map((d) => d.copies)));
  const total = $derived((days ?? []).reduce((sum, d) => sum + d.copies, 0));

  /** "Sat 13 Dec" for `2026-12-13`, read as a local date. */
  function label(day: string): string {
    const [y, m, d] = day.split("-").map(Number);
    return new Date(y!, m! - 1, d!).toLocaleDateString(undefined, {
      weekday: "short",
      day: "numeric",
      month: "short",
    });
  }
</script>

<section class="prints" data-testid="prints-by-day">
  <h3>Prints by day</h3>
  {#if error}
    <p class="error-text" role="alert">{error}</p>
  {:else if !days}
    <p class="muted">Loading…</p>
  {:else if days.length === 0}
    <p class="muted">Nothing printed in the last {SHOWN} days.</p>
  {:else}
    <p class="muted">
      {total.toLocaleString()}
      {total === 1 ? "print" : "prints"} in the last {SHOWN} days; days without prints
      are left out. Reprints count; undone prints do not.
    </p>
    <table>
      <thead>
        <tr>
          <th scope="col">Day</th>
          <th scope="col" class="num">Photos</th>
          <th scope="col" class="num">Prints</th>
          <th scope="col" class="share-col"></th>
        </tr>
      </thead>
      <tbody>
        {#each days as d (d.day)}
          <tr data-testid="prints-day-row">
            <th scope="row">{label(d.day)}</th>
            <td class="num">{d.photos.toLocaleString()}</td>
            <td class="num" data-testid="prints-day-copies"
              >{d.copies.toLocaleString()}</td
            >
            <td>
              <span class="track" aria-hidden="true"
                ><span class="bar" style:width={`${(d.copies / most) * 100}%`}
                ></span></span
              >
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</section>

<style>
  .prints {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    max-width: 40rem;
  }

  h3 {
    font-size: 0.95rem;
  }

  p {
    margin: 0;
  }

  table {
    border-collapse: collapse;
    width: 100%;
  }

  th,
  td {
    text-align: left;
    padding: 0.3rem 0.6rem 0.3rem 0;
    font-weight: 400;
  }

  thead th {
    color: var(--muted);
    font-size: 0.85rem;
  }

  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .share-col {
    width: 40%;
  }

  .track {
    display: flex;
    height: 0.6rem;
    min-width: 4rem;
    border-radius: 4px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .bar {
    display: block;
    height: 100%;
    background: var(--accent);
  }
</style>
