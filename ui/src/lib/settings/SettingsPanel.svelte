<script lang="ts">
  import {
    ApiError,
    getSettings,
    previewTemplate,
    reanalyzePhotos,
    templatePresets,
    updateSettings,
    type Settings,
    type SettingsUpdate,
    type TemplatePresetView,
    type TemplatePreview,
  } from "../api";
  import Reanalyze from "../analysis/Reanalyze.svelte";
  import PathInput from "../components/PathInput.svelte";
  import ImmediateDeleteConfirm from "../activity/ImmediateDeleteConfirm.svelte";
  import type {
    ColorLabel,
    DeleteAfterCopy,
    DeleteAfterImport,
    PairView,
  } from "../api";

  const LABELS: { value: ColorLabel | ""; label: string }[] = [
    { value: "", label: "No label" },
    { value: "red", label: "Red" },
    { value: "yellow", label: "Yellow" },
    { value: "green", label: "Green" },
    { value: "blue", label: "Blue" },
    { value: "purple", label: "Purple" },
  ];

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
  let presets = $state<TemplatePresetView[]>([]);
  let libraryRoot = $state("");
  let template = $state("");
  let sidecarNaming = $state<Settings["sidecar_naming"]>("file_extension");
  let pickLabel = $state<ColorLabel | null>("green");
  let autoLabel = $state<ColorLabel | null>("yellow");
  let deleteAfterCopy = $state<DeleteAfterCopy>("verified");
  let deleteAfterImport = $state<DeleteAfterImport>("never");
  /** Choosing deleting right after importing waits for a confirmation. */
  let confirmingImmediate = $state(false);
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
  let preview = $state<TemplatePreview | null>(null);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let saving = $state(false);

  const presetId = $derived(
    presets.find((p) => p.template === template.trim())?.id ?? "custom",
  );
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
        template.trim() !== saved.path_template ||
        sidecarNaming !== saved.sidecar_naming ||
        pickLabel !== saved.labels.pick ||
        autoLabel !== saved.labels.auto_pick ||
        deleteAfterCopy !== saved.delete_after_copy ||
        deleteAfterImport !== saved.delete_after_import ||
        pairView !== saved.pair_view ||
        seriesChanged ||
        rankingChanged ||
        rescanMinutes !== saved.import.rescan_minutes ||
        autoPickChanged),
  );

  $effect(() => {
    Promise.all([getSettings(), templatePresets()])
      .then(([settings, list]) => {
        presets = list;
        apply(settings);
      })
      .catch((e: unknown) => (error = ApiError.from(e).message));
  });

  // Live preview, debounced while typing.
  $effect(() => {
    const current = template;
    const timer = setTimeout(() => {
      previewTemplate(current)
        .then((p) => {
          if (current === template) preview = p;
        })
        .catch(() => {});
    }, 200);
    return () => clearTimeout(timer);
  });

  function apply(settings: Settings) {
    saved = settings;
    libraryRoot = settings.library_root ?? "";
    template = settings.path_template;
    sidecarNaming = settings.sidecar_naming;
    pickLabel = settings.labels.pick;
    autoLabel = settings.labels.auto_pick;
    deleteAfterCopy = settings.delete_after_copy;
    deleteAfterImport = settings.delete_after_import;
    pairView = settings.pair_view;
    maxGap = settings.series.max_gap_seconds;
    maxDistance = settings.series.max_distance;
    rescanMinutes = settings.import.rescan_minutes;
    autoPick = settings.auto_pick.enabled;
    autoPickPercent = Math.round(settings.auto_pick.min_quality * 100);
    weights = { ...settings.ranking };
    onchange?.(settings);
  }

  function choosePreset(id: string) {
    const preset = presets.find((p) => p.id === id);
    if (preset) template = preset.template;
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
      if (sidecarNaming !== saved.sidecar_naming)
        update.sidecar_naming = sidecarNaming;
      if (
        pickLabel !== saved.labels.pick ||
        autoLabel !== saved.labels.auto_pick
      )
        update.labels = { pick: pickLabel, auto_pick: autoLabel };
      if (deleteAfterCopy !== saved.delete_after_copy)
        update.delete_after_copy = deleteAfterCopy;
      if (deleteAfterImport !== saved.delete_after_import)
        update.delete_after_import = deleteAfterImport;
      if (pairView !== saved.pair_view) update.pair_view = pairView;
      if (libraryRoot.trim() !== (saved.library_root ?? ""))
        update.library_root = libraryRoot.trim();
      if (template.trim() !== saved.path_template)
        update.path_template = template.trim();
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
      and its folder structure apply when you go back to the library; every other
      setting applies everywhere.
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
        Imported photos are <strong>copied</strong> here. Your originals are only
        read: never moved, renamed, edited or deleted.
      </p>
    </div>

    <div class="field">
      <label class="label" for="preset">Folder structure</label>
      <select
        id="preset"
        value={presetId}
        onchange={(e) => choosePreset(e.currentTarget.value)}
      >
        {#each presets as preset (preset.id)}
          <option value={preset.id}>{preset.label}</option>
        {/each}
        <option value="custom" disabled={presetId !== "custom"}>Custom</option>
      </select>
      <input
        type="text"
        aria-label="Path template"
        bind:value={template}
        spellcheck="false"
        data-testid="path-template"
      />

      {#if preview?.error}
        <p class="error-text" role="alert" data-testid="template-error">
          {preview.error}
        </p>
      {:else if preview}
        <ul class="examples" data-testid="template-preview">
          {#each preview.examples as example (example.description)}
            <li>
              <span class="muted">{example.description}</span>
              {#each example.paths as path (path)}
                <code>{path}</code>
              {/each}
            </li>
          {/each}
        </ul>
      {/if}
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

  <div class="field">
    <label class="label" for="sidecar-naming">New XMP sidecars</label>
    <select
      id="sidecar-naming"
      bind:value={sidecarNaming}
      data-testid="sidecar-naming"
    >
      <option value="file_extension"
        >IMG_0042.CR3.xmp (darktable, digiKam)</option
      >
      <option value="base_name">IMG_0042.xmp (Lightroom, Bridge)</option>
    </select>
    <p class="hint muted">
      Picks, rejects and ratings are written to sidecars so other photo tools
      see them.
    </p>
  </div>

  <div class="field">
    <span class="label">Colour labels in sidecars</span>
    <div class="labels">
      <label>
        Picks
        <select
          value={pickLabel ?? ""}
          onchange={(e) =>
            (pickLabel = (e.currentTarget.value || null) as ColorLabel | null)}
          data-testid="pick-label"
        >
          {#each LABELS as option (option.value)}
            <option value={option.value}>{option.label}</option>
          {/each}
        </select>
      </label>
      <label>
        Auto-picked
        <select
          value={autoLabel ?? ""}
          onchange={(e) =>
            (autoLabel = (e.currentTarget.value || null) as ColorLabel | null)}
          data-testid="auto-pick-label"
        >
          {#each LABELS as option (option.value)}
            <option value={option.value}>{option.label}</option>
          {/each}
        </select>
      </label>
    </div>
    <p class="hint muted">
      darktable has no pick flag: it shows picks by this colour label (Lightroom
      and digiKam show it too). Auto-picked photos get theirs when you finish a
      folder. Labels you set in another tool are kept; changes apply to sidecars
      written from now on.
    </p>
  </div>

  <div class="field">
    <label class="label" for="delete-after-import">After importing</label>
    <select
      id="delete-after-import"
      value={confirmingImmediate ? "immediately" : deleteAfterImport}
      onchange={(e) => {
        const choice = e.currentTarget.value as DeleteAfterImport;
        // Permanent: confirmed before it can be saved.
        if (choice === "immediately") confirmingImmediate = true;
        else deleteAfterImport = choice;
      }}
      data-testid="delete-after-import"
    >
      <option value="never">Keep my originals</option>
      <option value="ask"
        >Offer to delete originals that are safely copied</option
      >
      <option value="immediately"
        >Delete each original right after it is safely copied</option
      >
    </select>
    <p class="hint muted">
      With the offer, <strong>Activity</strong> shows
      <strong>Delete originals…</strong> once a folder has been imported. Each
      original is deleted only if it matches the verified copy in your library,
      and only after you confirm. Deleting is permanent. Each import folder can
      override this in Activity.
      <strong>Delete each original right after…</strong> does the same checks for
      every photo as it is imported, without asking, so a library larger than the
      free disk space can be imported.
    </p>
  </div>

  <div class="field">
    <label class="label" for="delete-after-copy">After copying keepers</label>
    <select
      id="delete-after-copy"
      bind:value={deleteAfterCopy}
      data-testid="delete-after-copy"
    >
      <option value="verified">Clear folder deletes verified copies only</option
      >
      <option value="verified_and_rejects"
        >Clear folder deletes verified copies and rejects</option
      >
      <option value="never">Never delete originals</option>
    </select>
    <p class="hint muted">
      In a folder culled in place (a memory card), <strong>Clear folder…</strong
      >
      deletes the originals you copied, after checking each copy again. With rejects,
      rejected photos are deleted too, without a copy. Deleting is permanent and only
      happens when you click it.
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
      > until you pick or reject it. It is only a suggestion: it is not written to
      sidecars or exported as a pick.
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
      disabled={!dirty || saving || !!preview?.error || !!preview?.error}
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

{#if confirmingImmediate}
  <ImmediateDeleteConfirm
    onconfirm={() => {
      deleteAfterImport = "immediately";
      confirmingImmediate = false;
    }}
    oncancel={() => (confirmingImmediate = false)}
  />
{/if}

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

  .examples {
    list-style: none;
    margin: 0;
    padding: 0.6rem 0.7rem;
    background: var(--surface-2);
    border-radius: 8px;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    font-size: 0.85rem;
  }

  .examples li {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
    overflow-wrap: anywhere;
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

  .labels {
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem 1.4rem;
  }

  .labels label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
</style>
