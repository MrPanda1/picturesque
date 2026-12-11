<script lang="ts">
  import {
    ApiError,
    getSettings,
    reanalyzePhotos,
    updateSettings,
    type Settings,
    type SettingsUpdate,
  } from "../api";
  import Reanalyze from "../analysis/Reanalyze.svelte";
  import PathInput from "../components/PathInput.svelte";
  import type { PairView } from "../api";

  interface Props {
    /** Called whenever settings are loaded or saved. */
    onchange?: (settings: Settings) => void;
    /** Opens the setup wizard. */
    onsetup?: () => void;
    /** Shows the culling tour again. */
    ontour?: () => void;
    /** Whether a folder is culled in place (library settings do not apply). */
    inFolder?: boolean;
  }

  let { onchange, onsetup, ontour, inFolder = false }: Props = $props();

  let saved = $state<Settings | null>(null);
  let libraryRoot = $state("");
  let pairView = $state<PairView>("image");
  let maxGap = $state(10);
  let maxDistance = $state(16);
  let rescanMinutes = $state(5);
  let autoPick = $state(true);
  /** Minimum quality for auto-pick, in percent. */
  let autoPickPercent = $state(50);
  let weights = $state({
    sharpness: 0.6,
    exposure: 0.3,
    noise: 0.1,
  });
  const WEIGHT_LABELS = {
    sharpness: "Sharpness",
    exposure: "Exposure",
    noise: "Low noise",
  } as const;
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let saving = $state(false);

  const seriesChanged = $derived(
    saved !== null &&
      (maxGap !== saved.series.max_gap_seconds ||
        maxDistance !== saved.series.max_distance),
  );
  const rankingChanged = $derived(
    saved !== null &&
      (weights.sharpness !== saved.ranking.sharpness ||
        weights.exposure !== saved.ranking.exposure ||
        weights.noise !== saved.ranking.noise),
  );
  const autoPickChanged = $derived(
    saved !== null &&
      (autoPick !== saved.auto_pick.enabled ||
        autoPickPercent !== Math.round(saved.auto_pick.min_quality * 100)),
  );
  const dirty = $derived(
    saved !== null &&
      (libraryRoot.trim() !== (saved.library_root ?? "") ||
        pairView !== saved.pair_view ||
        seriesChanged ||
        rankingChanged ||
        rescanMinutes !== saved.import.rescan_minutes ||
        autoPickChanged),
  );

  $effect(() => {
    getSettings()
      .then(apply)
      .catch((e: unknown) => (error = ApiError.from(e).message));
  });

  function apply(settings: Settings) {
    saved = settings;
    libraryRoot = settings.library_root ?? "";
    pairView = settings.pair_view;
    maxGap = settings.series.max_gap_seconds;
    maxDistance = settings.series.max_distance;
    rescanMinutes = settings.import.rescan_minutes;
    autoPick = settings.auto_pick.enabled;
    autoPickPercent = Math.round(settings.auto_pick.min_quality * 100);
    weights = { ...settings.ranking };
    onchange?.(settings);
  }

  async function save() {
    if (!saved) return;
    saving = true;
    error = null;
    notice = null;
    try {
      const update: SettingsUpdate = {};
      if (seriesChanged)
        update.series = { max_gap_seconds: maxGap, max_distance: maxDistance };
      if (rankingChanged) update.ranking = { ...weights };
      if (autoPickChanged)
        update.auto_pick = {
          enabled: autoPick,
          min_quality: autoPickPercent / 100,
        };
      if (rescanMinutes !== saved.import.rescan_minutes)
        update.import = { rescan_minutes: rescanMinutes };
      if (pairView !== saved.pair_view) update.pair_view = pairView;
      if (libraryRoot.trim() !== (saved.library_root ?? ""))
        update.library_root = libraryRoot.trim();
      apply(await updateSettings(update));
      notice = "Saved.";
    } catch (e) {
      error = ApiError.from(e).message;
    } finally {
      saving = false;
    }
  }
</script>

<section class="card settings" aria-labelledby="settings-title">
  <div class="title">
    <h2 id="settings-title">Settings</h2>
    <span class="title-actions">
      {#if ontour}
        <button class="small" onclick={ontour} data-testid="open-tour"
          >Show the culling tour</button
        >
      {/if}
      {#if onsetup}
        <button class="small" onclick={onsetup} data-testid="open-setup"
          >Run setup again</button
        >
      {/if}
    </span>
  </div>

  {#if inFolder}
    <p class="notice" data-testid="settings-in-folder">
      You are culling <code>{saved?.open_folder}</code> in place. The library folder
      applies when you go back to the library; every other setting applies everywhere.
    </p>
  {:else}
    <div class="field">
      <span class="label">Library folder (output)</span>
      <PathInput
        label="Library folder"
        bind:value={libraryRoot}
        testid="library-root"
      />
      <p class="hint muted">
        Picturesque keeps its catalog here. Your photo files are only read:
        never moved, renamed, edited or deleted.
      </p>
    </div>
  {/if}

  <div class="field">
    <label class="inline">
      <span class="label">Check watched import folders every</span>
      <input
        type="number"
        min="0"
        max="1440"
        bind:value={rescanMinutes}
        data-testid="rescan-minutes"
      />
      minutes
    </label>
    <p class="hint muted">
      Folders also report new photos as they arrive; this catches what they
      miss, such as network shares. 0 checks only on changes and at start.
    </p>
  </div>

  <div class="field">
    <label class="label" for="pair-view">RAW+JPEG pairs</label>
    <select id="pair-view" bind:value={pairView} data-testid="pair-view">
      <option value="image">Show the camera's JPEG</option>
      <option value="raw">Show the RAW</option>
    </select>
    <p class="hint muted">
      When a camera saves a RAW and a JPEG of each photo, the grid, loupe and
      compare show this one. In the loupe, <kbd>R</kbd> switches to the other file.
    </p>
  </div>

  <fieldset class="field series">
    <legend class="label">Series</legend>
    <label class="inline">
      Longest pause between shots
      <input
        type="number"
        min="1"
        max="3600"
        bind:value={maxGap}
        data-testid="series-max-gap"
      />
      seconds
    </label>
    <label class="inline">
      Similarity limit
      <input
        type="number"
        min="0"
        max="32"
        bind:value={maxDistance}
        data-testid="series-max-distance"
      />
      bits (lower is stricter)
    </label>
    <p class="hint muted">
      Photos taken within this pause that look alike form a series.
    </p>
    <span class="label">Best photo of a series</span>
    <div class="weights">
      {#each ["sharpness", "exposure", "noise"] as const as key (key)}
        <label class="inline">
          {WEIGHT_LABELS[key]}
          <input
            type="number"
            min="0"
            step="0.1"
            bind:value={weights[key]}
            data-testid={`ranking-${key}`}
          />
        </label>
      {/each}
    </div>
    <p class="hint muted">
      How much each score counts when choosing the best photo; only the ratios
      matter.
    </p>
    <span class="label">Auto-pick</span>
    <label class="inline">
      <input
        type="checkbox"
        bind:checked={autoPick}
        data-testid="auto-pick-enabled"
      />
      Mark keepers with quality of at least
      <input
        type="number"
        min="0"
        max="100"
        step="5"
        bind:value={autoPickPercent}
        disabled={!autoPick}
        data-testid="auto-pick-quality"
      />
      %
    </label>
    <p class="hint muted">
      The best photo of each series (or a photo in none) closed is shown as <em
        >Auto-picked</em
      > until you pick or reject it. It is only a suggestion: it never counts as a
      pick.
    </p>
  </fieldset>

  <div class="field">
    <span class="label">Analysis</span>
    <p class="hint muted">
      Photos are analyzed once, after import. Analyze them again after a failed
      analysis,. Earlier results are used until the new ones are ready.
    </p>
    <Reanalyze
      reanalyze={reanalyzePhotos}
      label="Re-analyze all photos"
      confirm="Analyze every photo in the library again? This runs in the background and can take a while."
    />
  </div>

  <div class="actions">
    <button
      class="primary"
      onclick={save}
      disabled={!dirty || saving}
      data-testid="save-settings"
    >
      Save
    </button>
    {#if error}
      <span class="error-text" role="alert" data-testid="settings-error"
        >{error}</span
      >
    {:else if notice && !dirty}
      <span class="muted">{notice}</span>
    {/if}
  </div>
</section>

<style>
  .title {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }

  .title-actions {
    display: flex;
    gap: 0.5rem;
  }

  .title .small {
    padding: 0.2rem 0.6rem;
    font-size: 0.85rem;
  }

  .settings {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .label {
    font-weight: 600;
    font-size: 0.9rem;
  }

  .hint {
    margin: 0;
    font-size: 0.85rem;
  }

  .series {
    border: none;
    margin: 0;
    padding: 0;
  }

  .inline {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.9rem;
  }

  .weights {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 1rem;
  }

  .inline input {
    width: 5rem;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 0.8rem;
  }

  .notice {
    padding: 0.7rem 0.9rem;
    border-radius: var(--radius);
    background: var(--surface-2);
  }
</style>
