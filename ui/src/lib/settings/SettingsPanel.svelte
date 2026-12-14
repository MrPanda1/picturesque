<script lang="ts">
  import {
    ApiError,
    getSettings,
    updateSettings,
    type Settings,
    type SettingsUpdate,
  } from "../api";
  import type { PairView } from "../api";
  import PathInput from "../components/PathInput.svelte";

  interface Props {
    /** Called whenever settings are loaded or saved. */
    onchange?: (settings: Settings) => void;
    /** Shows the review tour again. */
    ontour?: () => void;
    /** Chooses another Review folder (the same as Open folder…). */
    onopenfolder?: () => void;
  }

  let { onchange, ontour, onopenfolder }: Props = $props();

  /** The output folders, as typed; "" is not set. */
  const OUTPUTS = [
    {
      key: "print_folder",
      label: "Print",
      hint: "Print copies go here for the printer software.",
    },
    {
      key: "reject_folder",
      label: "Reject",
      hint: "Rejected originals are moved here.",
    },
    {
      key: "completed_folder",
      label: "Completed",
      hint: "Originals are moved here once printed.",
    },
    {
      key: "staging_folder",
      label: "Staging",
      hint: "Print copies are written and checked here, then moved into Print complete. It must be on the same drive as Print.",
    },
  ] as const;
  type Output = (typeof OUTPUTS)[number]["key"];
  let folders = $state<Record<Output, string>>({
    print_folder: "",
    reject_folder: "",
    completed_folder: "",
    staging_folder: "",
  });
  let copies = $state({ default: 1, max: 99 });
  let autoAdvance = $state(true);
  let confirmReject = $state(false);
  let confirmCopies = $state(true);
  let rejectRest = $state(true);
  let perPack = $state(150);
  /** The display switches, each saved under the same name. */
  const SWITCHES = [
    {
      key: "apply_orientation",
      label: "Turn photos upright from their camera orientation",
      hint: "Off shows photos as the camera stored the pixels. The photo files are never changed.",
    },
    {
      key: "reopen_last_folder",
      label: "Reopen the Review folder at start",
      hint: "Off starts with no folder open; the last one is first in the folder menu.",
    },
    {
      key: "start_maximized",
      label: "Start with the window maximised",
      hint: "Takes effect the next time the app starts.",
    },
  ] as const;
  type Switch = (typeof SWITCHES)[number]["key"];
  let switches = $state<Record<Switch, boolean>>({
    apply_orientation: true,
    reopen_last_folder: true,
    start_maximized: true,
  });
  const switchChanged = (key: Switch) =>
    saved !== null && switches[key] !== saved[key];

  let saved = $state<Settings | null>(null);
  let pairView = $state<PairView>("image");
  let maxGap = $state(10);
  let maxDistance = $state(16);
  let rescanMinutes = $state(5);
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
  const folderChanged = (key: Output) =>
    saved !== null && folders[key].trim() !== (saved[key] ?? "");
  const copiesChanged = $derived(
    saved !== null &&
      (copies.default !== saved.copies.default ||
        copies.max !== saved.copies.max),
  );
  const dirty = $derived(
    saved !== null &&
      (pairView !== saved.pair_view ||
        OUTPUTS.some((o) => folderChanged(o.key)) ||
        copiesChanged ||
        autoAdvance !== saved.auto_advance ||
        confirmReject !== saved.confirm_reject ||
        confirmCopies !== saved.confirm_copies ||
        rejectRest !== saved.reject_rest ||
        perPack !== saved.paper.per_pack ||
        SWITCHES.some((s) => switchChanged(s.key)) ||
        seriesChanged ||
        rankingChanged ||
        rescanMinutes !== saved.import.rescan_minutes),
  );

  $effect(() => {
    getSettings()
      .then(apply)
      .catch((e: unknown) => (error = ApiError.from(e).message));
  });

  function apply(settings: Settings) {
    saved = settings;
    pairView = settings.pair_view;
    maxGap = settings.series.max_gap_seconds;
    maxDistance = settings.series.max_distance;
    rescanMinutes = settings.import.rescan_minutes;
    weights = { ...settings.ranking };
    for (const o of OUTPUTS) folders[o.key] = settings[o.key] ?? "";
    copies = { ...settings.copies };
    autoAdvance = settings.auto_advance;
    confirmReject = settings.confirm_reject;
    confirmCopies = settings.confirm_copies;
    rejectRest = settings.reject_rest;
    perPack = settings.paper.per_pack;
    for (const s of SWITCHES) switches[s.key] = settings[s.key];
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
      if (rescanMinutes !== saved.import.rescan_minutes)
        update.import = { rescan_minutes: rescanMinutes };
      if (pairView !== saved.pair_view) update.pair_view = pairView;
      for (const o of OUTPUTS)
        if (folderChanged(o.key)) update[o.key] = folders[o.key].trim() || null;
      if (copiesChanged) update.copies = { ...copies };
      if (autoAdvance !== saved.auto_advance) update.auto_advance = autoAdvance;
      if (confirmReject !== saved.confirm_reject)
        update.confirm_reject = confirmReject;
      if (confirmCopies !== saved.confirm_copies)
        update.confirm_copies = confirmCopies;
      if (rejectRest !== saved.reject_rest) update.reject_rest = rejectRest;
      if (perPack !== saved.paper.per_pack) update.paper_per_pack = perPack;
      for (const s of SWITCHES)
        if (switchChanged(s.key)) update[s.key] = switches[s.key];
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
          >Show the review tour</button
        >
      {/if}
    </span>
  </div>

  <fieldset class="field group" data-testid="settings-folders">
    <legend class="label">Folders</legend>
    <div class="folder">
      <span class="name">Review</span>
      <span class="path" data-testid="review-folder"
        >{saved?.open_folder ?? "No folder open"}</span
      >
      {#if onopenfolder}
        <button
          class="small"
          onclick={onopenfolder}
          data-testid="change-review-folder">Change…</button
        >
      {/if}
    </div>
    <p class="hint muted">
      Photos from the camera arrive here and are reviewed in place.
    </p>
    {#each OUTPUTS as o (o.key)}
      <div class="folder">
        <span class="name">{o.label}</span>
        <PathInput
          label={`${o.label} folder`}
          placeholder="Not set"
          bind:value={folders[o.key]}
          onsubmit={() => void save()}
          testid={o.key}
        />
        <button
          class="small"
          disabled={!folders[o.key]}
          onclick={() => (folders[o.key] = "")}
          data-testid={`clear-${o.key}`}>Clear</button
        >
      </div>
      <p class="hint muted">{o.hint}</p>
    {/each}
    <p class="hint muted">
      The folders must be different, and none may be inside another. Print may
      be on another drive than Review.
    </p>
  </fieldset>

  <fieldset class="field group">
    <legend class="label">Printing</legend>
    <label class="inline">
      Default copies
      <input
        type="number"
        min="1"
        max={copies.max}
        bind:value={copies.default}
        data-testid="copies-default"
      />
    </label>
    <label class="inline">
      Maximum copies
      <input
        type="number"
        min="1"
        max="99"
        bind:value={copies.max}
        data-testid="copies-max"
      />
    </label>
    <label class="inline">
      Prints per pack of paper and ink
      <input
        type="number"
        min="1"
        max="9999"
        bind:value={perPack}
        data-testid="paper-per-pack"
      />
    </label>
    <p class="hint muted">
      The Print button bar counts down from this. Correct the count from its
      "prints left" button when you put in new paper, or when the printer shows
      a different number.
    </p>
    <label class="inline">
      <input
        type="checkbox"
        bind:checked={autoAdvance}
        data-testid="auto-advance"
      />
      Move to the next photo after printing or rejecting
    </label>
    <label class="inline">
      <input
        type="checkbox"
        bind:checked={confirmReject}
        data-testid="confirm-reject"
      />
      Ask before rejecting a photo
    </label>
    <label class="inline">
      <input
        type="checkbox"
        bind:checked={confirmCopies}
        data-testid="confirm-copies"
      />
      Ask how many copies before printing
    </label>
    <p class="hint muted">
      Print then asks for the number of copies, starting from the count on the
      Review screen. Off prints at once.
    </p>
    <label class="inline">
      <input
        type="checkbox"
        bind:checked={rejectRest}
        data-testid="reject-rest"
      />
      Printing a photo rejects the other photos of its series
    </label>
    <p class="hint muted">
      The print dialog starts with this ticked or not; without the dialog it
      applies to every print of a single photo. One Undo brings them all back.
    </p>
  </fieldset>

  <fieldset class="field group" data-testid="settings-display">
    <legend class="label">Display and start</legend>
    {#each SWITCHES as s (s.key)}
      <label class="inline">
        <input
          type="checkbox"
          bind:checked={switches[s.key]}
          data-testid={s.key}
        />
        {s.label}
      </label>
      <p class="hint muted">{s.hint}</p>
    {/each}
  </fieldset>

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

  <fieldset class="field group">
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
  </fieldset>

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

  .group {
    border: none;
    margin: 0;
    padding: 0;
  }

  .folder {
    display: grid;
    grid-template-columns: 6rem 1fr auto;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.9rem;
  }

  .folder .name {
    font-weight: 600;
  }

  .folder .path {
    overflow-wrap: anywhere;
  }

  .inline input[type="checkbox"] {
    width: auto;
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
</style>
