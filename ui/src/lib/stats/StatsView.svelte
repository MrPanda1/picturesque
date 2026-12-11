<script lang="ts">
  import { ApiError, type GearStats, type LibraryStats } from "../api";

  interface Props {
    /** Loads the statistics (injectable for tests). */
    load: () => Promise<LibraryStats>;
    /** Whether the view is on screen; it reloads each time it is shown. */
    visible: boolean;
  }

  let { load, visible }: Props = $props();
  let stats = $state<LibraryStats | null>(null);
  let error = $state<string | null>(null);

  /** Focal lengths listed per camera. */
  const FOCAL_SHOWN = 5;

  $effect(() => {
    if (!visible) return;
    load()
      .then((s) => {
        stats = s;
        error = null;
      })
      .catch((e: unknown) => (error = ApiError.from(e).message));
  });

  const percent = (part: number, whole: number) =>
    whole === 0 ? "0%" : `${Math.round((part / whole) * 100)}%`;
  const share = (part: number, whole: number) =>
    whole === 0 ? 0 : (part / whole) * 100;
  const plural = (n: number, word: string) =>
    `${n.toLocaleString()} ${word}${n === 1 ? "" : "s"}`;

  /** The most used camera and lens (lists come most used first). */
  const topCamera = $derived(stats?.cameras[0] ?? null);
  const topLens = $derived(stats?.lenses[0] ?? null);
  const withFocal = $derived(
    stats?.cameras.filter((c) => c.focal_lengths.length > 0) ?? [],
  );
</script>

{#snippet table(gear: GearStats[], kind: string, testid: string)}
  <table data-testid={testid}>
    <thead>
      <tr>
        <th scope="col">{kind}</th>
        <th scope="col" class="num">Photos</th>
        <th scope="col" class="share-col">Share</th>
      </tr>
    </thead>
    <tbody>
      {#each gear as g (g.label)}
        <tr data-testid="gear-row">
          <th scope="row" class="name">{g.label}</th>
          <td class="num" data-testid="gear-photos"
            >{g.photos.toLocaleString()}</td
          >
          <td>
            <div class="share">
              <span class="track" aria-hidden="true"
                ><span
                  class="bar"
                  style:width={`${share(g.photos, stats!.photos)}%`}
                ></span></span
              >
              <span class="value">{percent(g.photos, stats!.photos)}</span>
            </div>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
{/snippet}

<div class="stats" data-testid="stats">
  <h2>Statistics</h2>
  <!-- A failure while drawing shows instead of a page stuck loading. -->
  <svelte:boundary>
    {#if error}
      <p class="error-text" role="alert">{error}</p>
    {:else if !stats}
      <p class="muted">Loading…</p>
    {:else if stats.photos === 0}
      <div class="empty" data-testid="stats-empty">
        <p class="muted">
          No photos yet. Statistics appear once the open folder has photos.
        </p>
      </div>
    {:else}
      <div class="tiles">
        <div class="tile">
          <span class="label">Photos in Review</span>
          <span class="big" data-testid="total-photos"
            >{stats.photos.toLocaleString()}</span
          >
        </div>
        <div class="tile">
          <span class="label">Most used camera</span>
          {#if topCamera}
            <span class="big name" data-testid="top-camera"
              >{topCamera.label}</span
            >
            <span class="muted">{plural(topCamera.photos, "photo")}</span>
          {:else}
            <span class="muted">No photos record their camera.</span>
          {/if}
        </div>
        <div class="tile">
          <span class="label">Most used lens</span>
          {#if topLens}
            <span class="big name" data-testid="top-lens">{topLens.label}</span>
            <span class="muted">{plural(topLens.photos, "photo")}</span>
          {:else}
            <span class="muted">No photos record their lens.</span>
          {/if}
        </div>
      </div>

      <section>
        <h3>Cameras</h3>
        {#if stats.cameras.length === 0}
          <p class="muted">No photos record their camera.</p>
        {:else}
          {@render table(stats.cameras, "Camera", "camera-stats")}
        {/if}
      </section>

      <section>
        <h3>Lenses</h3>
        {#if stats.lenses.length === 0}
          <p class="muted">No photos record their lens.</p>
        {:else}
          {@render table(stats.lenses, "Lens", "lens-stats")}
        {/if}
      </section>

      {#if withFocal.length > 0}
        <section>
          <h3>Most used focal lengths</h3>
          <div class="focal-grid">
            {#each withFocal as c (c.label)}
              {@const recorded = c.focal_lengths.reduce(
                (n, f) => n + f.count,
                0,
              )}
              <div class="focal" data-testid="focal-lengths">
                <h4>{c.label}</h4>
                <ol>
                  {#each c.focal_lengths.slice(0, FOCAL_SHOWN) as f (f.value)}
                    <li
                      title={`${plural(f.count, "photo")} at ${f.value} mm (${percent(f.count, recorded)})`}
                    >
                      <span class="mm">{f.value} mm</span>
                      <span class="track" aria-hidden="true"
                        ><span
                          class="bar focal-bar"
                          style:width={`${share(f.count, c.focal_lengths[0]!.count)}%`}
                        ></span></span
                      >
                      <span class="value">{percent(f.count, recorded)}</span>
                    </li>
                  {/each}
                </ol>
                {#if c.focal_lengths.length > FOCAL_SHOWN}
                  <p class="muted more">
                    and {plural(c.focal_lengths.length - FOCAL_SHOWN, "other")}
                  </p>
                {/if}
              </div>
            {/each}
          </div>
        </section>
      {/if}
    {/if}
    {#snippet failed(e)}
      <p class="error-text" role="alert" data-testid="stats-failed">
        Statistics could not be shown: {e instanceof Error
          ? e.message
          : String(e)}
      </p>
    {/snippet}
  </svelte:boundary>
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.6rem;
  }

  .stats {
    display: flex;
    flex-direction: column;
    gap: 1.2rem;
    max-width: 72rem;
  }

  h2 {
    font-size: 1.05rem;
  }

  h3 {
    font-size: 0.95rem;
    margin-bottom: 0.5rem;
  }

  h4 {
    font-size: 0.9rem;
    margin: 0 0 0.5rem;
  }

  p {
    margin: 0;
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(13rem, 1fr));
    gap: 0.8rem;
  }

  .tile {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    padding: 0.8rem 1rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    min-width: 0;
  }

  .label {
    font-size: 0.8rem;
    color: var(--muted);
  }

  .big {
    font-size: 1.5rem;
    font-weight: 600;
  }

  .big.name {
    font-size: 1.1rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tile .muted {
    font-size: 0.85rem;
  }

  section {
    min-width: 0;
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.9rem;
  }

  th,
  td {
    padding: 0.45rem 0.6rem;
    border-bottom: 1px solid var(--border);
    text-align: left;
    font-weight: normal;
  }

  thead th {
    font-size: 0.8rem;
    color: var(--muted);
  }

  th.name {
    font-weight: 500;
  }

  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .share-col {
    width: 32%;
  }

  .share {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }

  .track {
    flex: 1;
    display: flex;
    gap: 2px;
    height: 0.6rem;
    min-width: 4rem;
    border-radius: 4px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .bar {
    display: block;
    height: 100%;
    border-radius: 0 4px 4px 0;
    background: var(--accent);
  }

  .value {
    min-width: 2.6rem;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .focal-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(17rem, 1fr));
    gap: 0.8rem;
  }

  .focal {
    padding: 0.8rem 1rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }

  ol {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  li {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    font-size: 0.85rem;
  }

  .mm {
    min-width: 3.6rem;
    font-variant-numeric: tabular-nums;
  }

  .focal-bar {
    background: var(--info);
    border-radius: 0 4px 4px 0;
  }

  .more {
    margin-top: 0.4rem;
    font-size: 0.8rem;
  }
</style>
