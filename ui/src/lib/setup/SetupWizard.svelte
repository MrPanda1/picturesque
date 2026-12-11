<script lang="ts">
  import Icon from "../components/Icon.svelte";
  import * as api from "../api";
  import type { Settings } from "../api";
  import PathInput from "../components/PathInput.svelte";

  interface Props {
    /** Called when the wizard is finished or closed. */
    onclose: () => void;
    /** Called after a folder was opened to cull in place instead. */
    onopened?: (settings: Settings) => void;
  }

  let { onclose, onopened }: Props = $props();

  /** Instead of a library: cull a folder where it is (ADR-0013). */
  let inPlace = $state(false);
  let folderDraft = $state("");

  async function openInPlace(path: string) {
    if (!path.trim()) return;
    await run(async () => {
      const settings = await api.openFolder(path.trim());
      onopened?.(settings);
    });
  }

  async function chooseInPlace() {
    const picked = await api.pickFolders({
      multiple: false,
      title: "Folder to cull in place",
    });
    if (picked === null) inPlace = true;
    else if (picked[0]) await openInPlace(picked[0]);
  }

  let saved = $state<Settings | null>(null);
  let libraryRoot = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);

  const canGoOn = $derived(saved !== null && libraryRoot.trim() !== "");

  $effect(() => {
    api
      .getSettings()
      .then((settings) => {
        saved = settings;
        libraryRoot = settings.library_root ?? "";
      })
      .catch((e: unknown) => (error = api.ApiError.from(e).message));
  });

  /** Runs a step's change; stays on the step and shows why if it fails. */
  async function run(change: () => Promise<void>): Promise<boolean> {
    busy = true;
    error = null;
    try {
      await change();
      return true;
    } catch (e) {
      error = api.ApiError.from(e).message;
      return false;
    } finally {
      busy = false;
    }
  }

  function saveLibrary(): Promise<boolean> {
    return run(async () => {
      if (!saved) return;
      const update: api.SettingsUpdate = {};
      const root = libraryRoot.trim();
      if (root !== (saved.library_root ?? "")) update.library_root = root;
      if (Object.keys(update).length > 0)
        saved = await api.updateSettings(update);
    });
  }

  async function next() {
    if (await saveLibrary()) onclose();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      onclose();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="backdrop" role="presentation">
  <div
    class="dialog card"
    role="dialog"
    aria-modal="true"
    aria-labelledby="setup-title"
    data-testid="setup-wizard"
  >
    <header>
      <div>
        <h2 id="setup-title">Welcome to Picturesque</h2>
      </div>
      <button class="close" aria-label="Close" onclick={onclose}
        ><Icon name="x-mark" /></button
      >
    </header>

    {#if !saved}
      {#if !error}<p class="muted">Loading…</p>{/if}
    {:else}
      <section aria-label="Output folder">
        <h3>Choose the output folder for your library</h3>
        <p class="muted">
          Picturesque keeps its catalog in this folder. Choose an empty folder
          with enough free space.
        </p>
        <p class="safe" data-testid="setup-copy-only">
          Importing never moves, renames, edits or deletes your photos:
          Picturesque only reads them.
        </p>
        <PathInput
          label="Output folder"
          bind:value={libraryRoot}
          testid="setup-library-root"
          onsubmit={() => canGoOn && void next()}
        />
        <div class="in-place" data-testid="setup-in-place">
          {#if inPlace}
            <PathInput
              label="Folder to cull in place"
              bind:value={folderDraft}
              onsubmit={(p) => void openInPlace(p)}
              testid="setup-in-place-path"
            />
            <button
              class="small"
              disabled={busy || !folderDraft.trim()}
              onclick={() => void openInPlace(folderDraft)}>Open</button
            >
          {:else}
            <button
              class="link"
              disabled={busy}
              onclick={() => void chooseInPlace()}
              data-testid="setup-open-folder"
              >Or cull a folder where it is, without a library…</button
            >
            <span class="muted small-note"
              >Nothing is copied; decisions stay in Picturesque (for example a
              camera folder or a memory card).</span
            >
          {/if}
        </div>
      </section>
    {/if}

    {#if error}
      <p class="error-text" role="alert">{error}</p>
    {/if}

    <footer>
      <span class="spacer"></span>
      <button
        class="primary"
        onclick={() => void next()}
        disabled={busy || !canGoOn}
        data-testid="setup-next">Done</button
      >
    </footer>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: grid;
    place-items: center;
    background: var(--scrim);
  }

  .dialog {
    width: min(38rem, calc(100vw - 2rem));
    max-height: calc(100vh - 2rem);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    background: var(--bg);
  }

  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 1rem;
  }

  h2 {
    font-size: 1.2rem;
  }

  h3 {
    font-size: 1rem;
    margin-bottom: 0.3rem;
  }

  .close {
    border: none;
    background: none;
    color: var(--muted);
  }

  section {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }

  section p {
    margin: 0;
  }

  .safe {
    padding: 0.5rem 0.7rem;
    border-left: 3px solid var(--accent);
    border-radius: 4px;
    background: var(--surface-2);
  }

  footer {
    display: flex;
    gap: 0.5rem;
    align-items: center;
  }

  .spacer {
    flex: 1;
  }

  .in-place {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem 0.6rem;
    margin: 0.8rem 0;
  }

  .small-note {
    font-size: 0.82rem;
  }
</style>
