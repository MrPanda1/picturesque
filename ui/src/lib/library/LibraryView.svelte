<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import * as api from "../api";
  import { AnalysisProgress } from "./analysis.svelte";
  import Compare from "./Compare.svelte";
  import Tour from "../tour/Tour.svelte";
  import { REVIEW_TOUR } from "../tour/steps";
  import FilterPanel from "./FilterPanel.svelte";
  import { Filters } from "./filters.svelte";
  import { neighbour, type Direction, type Layout } from "./layout";
  import Loupe from "./Loupe.svelte";
  import ActionBar from "./ActionBar.svelte";
  import { Copies } from "./copies.svelte";
  import PrintDialog from "./PrintDialog.svelte";
  import { PrintPrompt } from "./print-prompt.svelte";
  import { Routing, type Target } from "./routing.svelte";
  import { Selection } from "./selection.svelte";
  import { LibraryStore } from "./store.svelte";
  import Timeline from "./Timeline.svelte";

  interface Props {
    /** Opens the import activity. */
    onactivity?: () => void;
    /** Asks for a folder to open. */
    onopenfolder?: () => void;
    /** Whether to show the review tour (once photos are on screen). */
    tour?: boolean;
    /** Called when the tour is finished or skipped. */
    ontourend?: () => void;
    /** Whether photos are being imported. */
    importing?: boolean;
    store?: LibraryStore;
    selection?: Selection;
    /** Background analysis progress, shared with the header. */
    analysis?: AnalysisProgress;
    /** The open folder photo paths are relative to; `null` when none is
     * open, `undefined` until the settings are loaded. */
    openFolder?: string | null;
    /** What to set before printing or rejecting; `null` when every
     * folder is chosen. */
    outputsMissing?: string | null;
    /** Why new photos are not coming in (the Review folder cannot be
     * read, the catalog disk is full); `null` when they are. */
    importPaused?: string | null;
    /** Opens Settings. */
    onsettings?: () => void;
    /** After an action in the loupe, show the next photo (else close). */
    autoAdvance?: boolean;
    /** Ask before rejecting. */
    confirmReject?: boolean;
    /** Ask how many copies before printing. */
    confirmCopies?: boolean;
    /** Why the Print button is off (a folder is not set); `null` when on. */
    printBlocked?: string | null;
    /** Why the Reject button is off; `null` when on. */
    rejectBlocked?: string | null;
    /** The copy count Print starts at, and its maximum (Settings). */
    copySettings?: { default: number; max: number };
    routing?: Routing;
    copies?: Copies;
  }

  let {
    onactivity,
    onopenfolder,
    tour = false,
    ontourend,
    importing = false,
    store = new LibraryStore(api),
    selection = new Selection(),
    analysis = new AnalysisProgress(api),
    openFolder,
    outputsMissing = null,
    importPaused = null,
    onsettings,
    autoAdvance = true,
    confirmReject = false,
    confirmCopies = false,
    printBlocked = null,
    rejectBlocked = null,
    copySettings = { default: 1, max: 99 },
    routing = new Routing(api),
    copies = new Copies(),
  }: Props = $props();

  $effect(() => copies.configure(copySettings.default, copySettings.max));
  // A print that stopped halfway before a restart still waits for a choice.
  $effect(() => void routing.check());

  const filters = new Filters();
  let showFilters = $state(true);

  // Reload whenever the filters change; indices change, so selection resets.
  let lastFilter: string | null = null;
  $effect(() => {
    const query = filters.toQuery();
    const key = JSON.stringify(query);
    if (key === lastFilter) return;
    const first = lastFilter === null;
    lastFilter = key;
    filters.save();
    if (!first) selection.clear();
    void store.setFilter(query);
  });

  /** The photo keyboard actions apply to, shown in the toolbar. */
  const focused = $derived(
    selection.focus === null ? undefined : store.photos[selection.focus],
  );

  /** Index of the photo open in the loupe. */
  let loupe = $state<number | null>(null);
  let layout = $state<Layout>();

  const ARROWS: Record<string, Direction> = {
    ArrowLeft: "left",
    ArrowRight: "right",
    ArrowUp: "up",
    ArrowDown: "down",
  };

  /** The photos a key applies to: the loupe photo, else the selection. */
  function targets(): number[] {
    if (loupe !== null) return [loupe];
    if (selection.size > 0) return [...selection.selected];
    return selection.focus === null ? [] : [selection.focus];
  }

  /** Moves through the grid; returns whether the key was used. */
  function navigate(e: KeyboardEvent): boolean {
    const total = store.total;
    if (total === 0) return false;
    const from = selection.focus ?? -1;
    const direction = ARROWS[e.key];
    let to: number | null = null;
    if (direction)
      to =
        from < 0
          ? 0
          : layout
            ? neighbour(layout.rows, from, direction, total)
            : from;
    else if (e.key === "Home") to = 0;
    else if (e.key === "End") to = total - 1;
    else if (e.key === "Escape") {
      selection.clear();
      return true;
    }
    if (to === null) return false;
    void store.ensureLoaded(to);
    selection.moveTo(to, total, e.shiftKey);
    return true;
  }

  let seriesError = $state<string | null>(null);

  /** Reloads the photos; the selection and the loupe stay on the same
   * photos, wherever new arrivals or series changes put them (§4.3). */
  function refresh(): Promise<void> {
    return store.refresh((reindex) => {
      selection.remap(reindex, store.total);
      if (loupe === null) return;
      const at = reindex(loupe) ?? Math.min(loupe, store.total - 1);
      loupe = at < 0 ? null : at;
    });
  }

  /** `s` / `j`: splits the series before the target photo, or joins it to
   * the photo taken before it; again removes the correction. */
  async function correctSeries(edit: api.SeriesEditView) {
    const [index] = targets();
    const photo = index === undefined ? undefined : store.photos[index];
    if (!photo) return;
    seriesError = null;
    try {
      const current = await api.photoSeries(photo.id);
      await api.editSeries(photo.id, current.edit === edit ? null : edit);
      await refresh();
    } catch (e) {
      seriesError = api.ApiError.from(e).message;
    }
  }

  /** The open comparison. */
  let compare = $state<{
    ids: number[];
    activeId?: number;
    scores?: Record<number, number | null>;
  } | null>(null);

  /** `c`: compares the selected photos, or else the series of the target
   * photo (best first). */
  async function openCompare() {
    seriesError = null;
    const focusId =
      (loupe !== null ? store.photos[loupe]?.id : undefined) ??
      (selection.focus !== null
        ? store.photos[selection.focus]?.id
        : undefined);
    if (loupe === null && selection.size >= 2) {
      const ids = [...selection.selected]
        .sort((a, b) => a - b)
        .map((i) => store.photos[i]?.id)
        .filter((id): id is number => id !== undefined);
      compare = { ids, activeId: focusId };
      return;
    }
    const [index] = targets();
    const photo = index === undefined ? undefined : store.photos[index];
    if (!photo || photo.series_id === null) {
      seriesError =
        "Select two or more photos, or a photo in a series, to compare.";
      return;
    }
    try {
      const series = await api.photoSeries(photo.id);
      if (series.ranking.length < 2) return;
      compare = {
        ids: series.ranking.map((r) => r.photo_id),
        activeId: photo.id,
        scores: Object.fromEntries(
          series.ranking.map((r) => [r.photo_id, r.score]),
        ),
      };
      loupe = null;
    } catch (e) {
      seriesError = api.ApiError.from(e).message;
    }
  }

  const SERIES_KEYS: Record<string, () => Promise<void>> = {
    b: chooseBest,
    c: openCompare,
    s: () => correctSeries("split"),
    j: () => correctSeries("join"),
  };

  function closeCompare(activeId: number | undefined) {
    compare = null;
    const index = store.photos.findIndex((p) => p.id === activeId);
    if (index >= 0) selection.click(index);
  }

  /** `b`: makes the target photo the best of its series, or withdraws
   * the choice when it already is. */
  async function chooseBest() {
    const [index] = targets();
    const photo = index === undefined ? undefined : store.photos[index];
    if (!photo || photo.series_id === null) return;
    seriesError = null;
    try {
      const series = await api.chooseBest(photo.id, !photo.best_in_series);
      // Recomputed synchronously: show it without waiting for the event.
      if (series.series_id !== null) await refresh();
    } catch (e) {
      seriesError = api.ApiError.from(e).message;
      return;
    }
  }

  /** The active photo of the open comparison. */
  let compareCurrent = $state<Target | undefined>();

  /** What Print and Reject apply to, by key or button: the active photo
   * in compare, the loupe photo, else each selected photo, else the
   * focused one. */
  function chosen(): Target[] {
    if (compare) return compareCurrent ? [compareCurrent] : [];
    return targets()
      .sort((a, b) => a - b)
      .map((i) => store.photos[i])
      .filter((p) => p !== undefined)
      .map((p) => ({ id: p.id, name: p.file_name }));
  }
  const chosenCount = $derived(chosen().length);

  /** `x`: rejects the chosen photos. The grid focus stays at its place,
   * on the next photo. */
  async function reject(photos = chosen()) {
    afterRouting(await routing.reject(photos, confirmReject));
  }

  /** The question before printing, when `confirmCopies` is on. */
  const prompt = new PrintPrompt();

  /** `p`: prints the chosen photos with the copy count shown, after
   * asking how many when `confirmCopies` is on. */
  async function print(photos = chosen()) {
    if (routing.busy || photos.length === 0) return;
    if (confirmCopies) prompt.start(photos, copies.count, copies.max);
    else afterRouting(await routing.print(photos, copies.count));
  }

  /** The copies question was answered; the count is for this print only. */
  async function printAsked() {
    const answer = prompt.finish();
    if (answer)
      afterRouting(await routing.print(answer.targets, answer.copies));
  }

  /** The operator chose for the print that stopped halfway. */
  async function resolve(action: api.ResolveAction) {
    if (await routing.resolve(action)) await refresh();
  }

  async function answer(yes: boolean) {
    afterRouting(await routing.answer(yes));
  }

  async function afterRouting(done: number[]) {
    if (done.length === 0) return;
    const inLoupe = loupe !== null;
    if (compare) {
      compare = null;
      loupe = null;
    }
    await refresh();
    if (inLoupe && !autoAdvance) loupe = null;
    const at = loupe ?? selection.focus;
    if (at !== null) selection.click(at);
  }

  /** `u`: undoes the latest action and selects the photo brought back. */
  async function undo() {
    const undone = await routing.undo();
    if (!undone) return;
    compare = null;
    await refresh();
    const index = store.photos.findIndex((p) => p.id === undone.photo_id);
    if (index < 0) return;
    selection.click(index);
    if (loupe !== null) loupe = index;
  }

  function open(index: number) {
    selection.click(index);
    loupe = index;
  }

  function onkeydown(e: KeyboardEvent) {
    const target = e.target instanceof Element ? e.target : null;
    if (
      e.defaultPrevented ||
      target?.closest("input, select, textarea, [contenteditable]")
    )
      return;
    // The library is hidden while the Import tab is shown; the compare
    // view and the reject confirmation handle their own keys.
    if (
      !section?.offsetParent ||
      routing.confirming ||
      routing.unfinished ||
      prompt.open
    )
      return;
    const plain = !e.ctrlKey && !e.metaKey && !e.altKey;
    // The copy count works everywhere, compare included.
    if (plain && copies.key(e.key)) {
      e.preventDefault();
      return;
    }
    if (compare) return;
    let used = false;
    if (plain && e.key.toLowerCase() === "p") {
      void print();
      used = true;
    } else if (plain && e.key.toLowerCase() === "x") {
      void reject();
      used = true;
    } else if (plain && e.key.toLowerCase() === "u") {
      void undo();
      used = true;
    }
    const seriesAction = SERIES_KEYS[e.key.toLowerCase()];
    if (!used && plain && seriesAction) {
      void seriesAction();
      used = true;
    }
    if (!used && loupe === null) {
      if (e.key === "Enter" && selection.focus !== null) {
        open(selection.focus);
        used = true;
      } else if (e.key === " " && !e.ctrlKey && !e.metaKey && !e.altKey) {
        selection.toggleFocus();
        used = true;
      } else {
        used = navigate(e);
      }
    }
    if (used) e.preventDefault();
  }

  let section: HTMLElement | undefined = $state();
  /** The Print, Reject and Undo buttons, once a folder is open. */
  const showActions = $derived(!!store.facets && !!openFolder);

  /** While importing, new photos show up at most this often (and this
   * soon after being imported: station testing, note 4). */
  const LIVE_REFRESH_MS = 500;
  let lastImported: number | null = null;
  let liveTimer: ReturnType<typeof setTimeout> | undefined;

  function photosImported() {
    if (liveTimer) return;
    liveTimer = setTimeout(() => {
      liveTimer = undefined;
      void (store.total === 0 ? store.load() : refresh());
    }, LIVE_REFRESH_MS);
  }

  $effect(() => {
    // Loading and following events is idempotent, so a shared progress
    // can be followed here too.
    void analysis.load();
    const unsubscribe = api.onAppEvent((event) => {
      if (event.type === "pipeline_progress") {
        if (event.imported !== lastImported) photosImported();
        lastImported = event.imported;
      } else if (event.type === "series_changed") void refresh();
      analysis.handle(event);
    });
    return () => {
      unsubscribe();
      clearTimeout(liveTimer);
    };
  });
</script>

<svelte:window {onkeydown} />

<section
  class="library"
  class:with-actions={showActions}
  aria-label="Review"
  bind:this={section}
>
  {#if outputsMissing}
    <p class="outputs-notice" role="status" data-testid="outputs-missing">
      {outputsMissing}
      {#if onsettings}
        <button class="small" onclick={onsettings}>Open Settings</button>
      {/if}
    </p>
  {/if}
  {#if importPaused}
    <p
      class="outputs-notice error-text"
      role="alert"
      data-testid="import-paused"
    >
      Importing paused: {importPaused}.
    </p>
  {/if}
  {#if routing.message}
    <p
      class="outputs-notice toast"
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
  {#if routing.confirming}
    <div class="backdrop">
      <div
        class="confirm card"
        role="alertdialog"
        aria-modal="true"
        aria-label="Confirm reject"
        data-testid="reject-confirm"
        tabindex="-1"
        onkeydown={(e) => {
          // Keep the keys from the loupe, compare and grid behind.
          e.stopPropagation();
          if (e.key === "Escape") void answer(false);
        }}
      >
        <p>{routing.question}</p>
        <p class="muted">It moves to the Reject folder. U brings it back.</p>
        <div class="buttons">
          <button onclick={() => void answer(false)}>Cancel</button>
          <!-- svelte-ignore a11y_autofocus -->
          <button
            class="primary"
            autofocus
            onclick={() => void answer(true)}
            data-testid="reject-confirm-yes">Reject</button
          >
        </div>
      </div>
    </div>
  {/if}
  {#if routing.unfinished?.kind === "print"}
    <div class="backdrop">
      <div
        class="confirm card"
        role="alertdialog"
        aria-modal="true"
        aria-label="Unfinished print"
        data-testid="print-unfinished"
        tabindex="-1"
        onkeydown={(e) => e.stopPropagation()}
      >
        <p>
          Printing {routing.unfinished.photo_name} stopped: {routing.unfinished
            .delivered} of {routing.unfinished.copies} copies reached the Print folder.
        </p>
        {#if routing.unfinished.error}
          <p class="muted">{routing.unfinished.error}</p>
        {/if}
        <p class="muted">
          Send the remaining copies and move the photo to Completed, or cancel:
          our copies still in Print are removed and the photo stays in Review.
        </p>
        <div class="buttons">
          <button
            disabled={routing.busy}
            onclick={() => void resolve("cancel")}
            data-testid="print-cancel">Cancel print</button
          >
          <!-- svelte-ignore a11y_autofocus -->
          <button
            class="primary"
            autofocus
            disabled={routing.busy}
            onclick={() => void resolve("finish")}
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
            onclick={() => void resolve("dismiss")}
            data-testid="operation-dismiss">I've fixed it</button
          >
        </div>
      </div>
    </div>
  {/if}
  {#if store.error}
    <p class="error-text" role="alert">{store.error}</p>
  {:else if store.facets && store.total === 0 && !filters.active}
    <div class="empty card" data-testid="library-empty">
      {#if importing}
        <h2>Importing…</h2>
        <p class="muted">Photos appear here as soon as they are imported.</p>
        <button onclick={() => onactivity?.()}>Show activity</button>
      {:else if openFolder === null}
        <h2>No folder open</h2>
        <p class="muted">
          Open the folder your photos arrive in. They are reviewed where they
          are; new ones show up as they arrive.
        </p>
        <button
          class="primary"
          onclick={() => onopenfolder?.()}
          data-testid="empty-open-folder">Open folder…</button
        >
      {:else}
        <h2>No photos in this folder</h2>
        <p class="muted">
          Photos in this folder and its subfolders appear here; new ones too, as
          they arrive. Open another folder from the folder menu at the top left.
        </p>
      {/if}
    </div>
  {:else if store.facets}
    <div class="bar">
      <button
        class="small"
        aria-pressed={showFilters}
        onclick={() => (showFilters = !showFilters)}
        data-testid="toggle-filters"><Icon name="funnel" /> Filters</button
      >
      <span data-testid="library-count"
        >{store.reviewTotal === store.total
          ? `${store.total} in Review`
          : `${store.total} shown · ${store.reviewTotal} in Review`}</span
      >
      {#if focused}
        <span class="current" data-testid="library-current"
          ><span class="name">{focused.file_name}</span>
          <span class="muted">{(selection.focus ?? 0) + 1} / {store.total}</span
          ></span
        >
      {/if}
      {#each filters.chips as chip (chip.label)}
        <span class="chip"
          >{chip.label}
          <button
            aria-label={`Remove filter ${chip.label}`}
            onclick={chip.clear}><Icon name="x-mark" /></button
          ></span
        >
      {/each}
      {#if filters.active}
        <button
          class="link"
          onclick={() => filters.clear()}
          data-testid="clear-filters">Clear all</button
        >
      {/if}
      {#if selection.size > 0}
        <span class="muted" data-testid="selection-count"
          >{selection.size} selected</span
        >
      {/if}
      <div class="group" role="group" aria-label="View">
        <select
          class="small"
          bind:value={filters.sort}
          aria-label="Sort"
          data-testid="sort"
        >
          <option value="captured_asc">Oldest first</option>
          <option value="captured_desc">Newest first</option>
          <option value="imported_desc">Recently imported</option>
          <option value="quality_desc">Best quality first</option>
        </select>
        <button
          class="small"
          aria-pressed={filters.stacked}
          onclick={() => {
            filters.stacked = !filters.stacked;
            filters.expanded.clear();
          }}
          title="Show each series as its best photo"
          data-testid="toggle-stack"
          ><Icon name="rectangle-stack" /> Stack series</button
        >
      </div>
      <div class="group" role="group" aria-label="Actions">
        <button
          class="small"
          onclick={() => openCompare()}
          disabled={selection.focus === null && selection.size === 0}
          title="Compare the selected photos, or the selected photo's series (C)"
          data-testid="open-compare"><Icon name="squares-2x2" /> Compare</button
        >
      </div>
      <!-- Status stays at the right, even when the bar wraps. -->
      <div class="trailing">
        {#if seriesError}
          <span class="error-text" role="alert">{seriesError}</span>
        {/if}
      </div>
    </div>
    <div class="body">
      {#if showFilters}
        <aside class="filters">
          <FilterPanel {filters} facets={store.facets} />
        </aside>
      {/if}
      <div class="grid">
        {#if store.total === 0}
          <div class="no-match">
            <p class="muted" data-testid="no-match">
              No photos match these filters.
            </p>
            {#if filters.active}
              <button
                onclick={() => filters.clear()}
                data-testid="no-match-clear">Clear filters</button
              >
            {/if}
          </div>
        {:else}
          <Timeline
            {store}
            {selection}
            onopen={open}
            onlayout={(l) => (layout = l)}
            onvisible={(ids) => analysis.visible(ids)}
            stacked={filters.stacked}
            expanded={filters.expanded}
            onstack={(id) => filters.toggleExpanded(id)}
            showQuality={filters.sort === "quality_desc"}
          />
        {/if}
      </div>
    </div>
    {#if tour && store.total > 0 && loupe === null && !compare}
      <Tour steps={REVIEW_TOUR} onend={() => ontourend?.()} />
    {/if}
    {#if compare}
      <Compare
        copies={copies.count}
        ids={compare.ids}
        activeId={compare.activeId}
        scores={compare.scores}
        onclose={closeCompare}
        onactive={(photo) => (compareCurrent = photo)}
        onreject={(photo) => void reject([photo])}
        onprint={(photo) => void print([photo])}
        onundo={() => void undo()}
      />
    {/if}
    {#if loupe !== null}
      <Loupe
        {store}
        copies={copies.count}
        folder={openFolder ?? null}
        index={loupe}
        onnavigate={(i) => {
          loupe = i;
          selection.click(i);
        }}
        onclose={() => (loupe = null)}
      />
    {/if}
  {/if}
  {#if showActions}
    <ActionBar
      {copies}
      targets={chosenCount}
      {printBlocked}
      {rejectBlocked}
      busy={routing.busy}
      onprint={() => void print()}
      onreject={() => void reject()}
      onundo={() => void undo()}
    />
  {/if}
  {#if prompt.open}
    <PrintDialog {prompt} onprint={() => void printAsked()} />
  {/if}
</section>

<style>
  .library {
    /* The action bar's height; the loupe and compare end above it. */
    --action-bar: 4.5rem;
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .library.with-actions {
    padding-bottom: var(--action-bar);
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 0.75rem;
    padding-bottom: 0.6rem;
    font-size: 0.9rem;
  }

  .current {
    display: inline-flex;
    gap: 0.4rem;
    min-width: 0;
  }

  .current .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 20rem;
  }

  .group {
    display: flex;
    align-items: center;
    gap: 0.35rem;
  }

  .trailing {
    margin-left: auto;
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: 0.5rem 0.75rem;
  }

  .small {
    height: 2rem;
    padding: 0.2rem 0.7rem;
    font-size: 0.85rem;
  }

  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 1.2rem;
  }

  .filters {
    width: 15rem;
    flex-shrink: 0;
    overflow-y: auto;
    padding-right: 0.2rem;
  }

  .grid {
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 0.2rem;
    padding: 0.1rem 0.2rem 0.1rem 0.6rem;
    border-radius: 999px;
    background: var(--surface-2);
    font-size: 0.82rem;
  }

  .chip button,
  .link {
    border: none;
    background: none;
    padding: 0.1rem 0.35rem;
    color: var(--muted);
    font-size: 0.82rem;
  }

  .chip button {
    display: inline-flex;
    padding: 0.2rem;
    border-radius: 999px;
    --icon-size: 0.9rem;
  }

  .chip button:hover,
  .link:hover {
    background: none;
    color: var(--fg);
  }

  .link {
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .no-match {
    margin-top: 3rem;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.6rem;
  }

  .outputs-notice {
    display: flex;
    align-items: center;
    gap: 0.8rem;
    margin: 0 0 0.6rem;
    padding: 0.45rem 0.8rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
    font-size: 0.9rem;
  }

  .toast {
    position: fixed;
    bottom: calc(var(--action-bar) + 0.8rem);
    left: 50%;
    transform: translateX(-50%);
    z-index: 60;
    max-width: min(40rem, 90vw);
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

  .empty {
    max-width: 28rem;
    margin: 3rem auto;
    text-align: center;
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
    align-items: center;
  }

  .empty p {
    margin: 0;
  }
</style>
