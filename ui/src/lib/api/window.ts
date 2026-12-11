import { isTauri } from "@tauri-apps/api/core";

/** Switches the app window in and out of full screen. */
export interface WindowControl {
  isFullscreen(): Promise<boolean>;
  setFullscreen(on: boolean): Promise<void>;
  /** Calls `handler` when full screen changes outside the app (the
   * browser's own Esc). */
  onChange?(handler: (on: boolean) => void): void;
}

/** The desktop window. On Windows only the app leaves full screen. */
export const tauriWindow: WindowControl = {
  async isFullscreen() {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    return getCurrentWindow().isFullscreen();
  },
  async setFullscreen(on) {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().setFullscreen(on);
  },
};

/** The page, through the DOM Fullscreen API (browser and dev server). */
export function domWindow(doc: Document = document): WindowControl {
  return {
    isFullscreen: async () => !!doc.fullscreenElement,
    async setFullscreen(on) {
      if (on) await doc.documentElement.requestFullscreen();
      else if (doc.fullscreenElement) await doc.exitFullscreen();
    },
    onChange(handler) {
      doc.addEventListener("fullscreenchange", () =>
        handler(!!doc.fullscreenElement),
      );
    },
  };
}

/**
 * Full-screen mode: F toggles it, Esc leaves it. Esc leaves full screen
 * before it does anything else (closing the loupe, clearing the
 * selection), so `onkey` decides synchronously from the known state.
 */
export class FullScreen {
  private on = false;

  constructor(
    private readonly window: WindowControl = isTauri()
      ? tauriWindow
      : domWindow(),
  ) {
    window.onChange?.((on) => (this.on = on));
    void window
      .isFullscreen()
      .then((on) => (this.on = on))
      .catch(() => {});
  }

  get active(): boolean {
    return this.on;
  }

  async set(on: boolean): Promise<void> {
    this.on = on;
    try {
      await this.window.setFullscreen(on);
    } catch {
      // Refused (no user gesture, unsupported): stay as the window is.
      this.on = await this.window.isFullscreen().catch(() => false);
    }
  }

  /** Handles F and Esc; returns whether the key was used. */
  onkey(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "altKey">) {
    if (e.ctrlKey || e.metaKey || e.altKey) return false;
    if (e.key === "f" || e.key === "F") {
      void this.set(!this.on);
      return true;
    }
    if (e.key === "Escape" && this.on) {
      void this.set(false);
      return true;
    }
    return false;
  }
}
