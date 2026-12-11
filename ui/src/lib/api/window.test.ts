import { describe, expect, it, vi } from "vitest";
import { domWindow, FullScreen, type WindowControl } from "./window";

/** A window that is full screen when `state.on`. */
function fakeWindow(on = false) {
  const state = { on };
  const control: WindowControl = {
    isFullscreen: vi.fn(async () => state.on),
    setFullscreen: vi.fn(async (v: boolean) => void (state.on = v)),
  };
  return { state, control };
}

const key = (k: string, mods: Partial<KeyboardEvent> = {}) => ({
  key: k,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  ...mods,
});

describe("FullScreen", () => {
  it.each([
    ["f", false, true, true],
    ["F", true, true, false],
    ["Escape", true, true, false],
    // Not full screen: Esc is left to the loupe and the selection.
    ["Escape", false, false, false],
    ["x", false, false, false],
  ])(
    "%s when full screen is %s: used %s, then %s",
    async (k, on, used, after) => {
      const { state, control } = fakeWindow(on);
      const fs = new FullScreen(control);
      await Promise.resolve();

      expect(fs.onkey(key(k))).toBe(used);
      await vi.waitFor(() => expect(state.on).toBe(after));
      expect(fs.active).toBe(after);
    },
  );

  it("ignores F with a modifier", () => {
    const { control } = fakeWindow();
    expect(new FullScreen(control).onkey(key("f", { ctrlKey: true }))).toBe(
      false,
    );
    expect(control.setFullscreen).not.toHaveBeenCalled();
  });

  it("follows the window when it is refused", async () => {
    const { control } = fakeWindow();
    vi.mocked(control.setFullscreen).mockRejectedValue(new Error("no"));
    const fs = new FullScreen(control);

    await fs.set(true);

    expect(fs.active).toBe(false);
  });
});

describe("domWindow", () => {
  it("uses the DOM Fullscreen API and reports changes", async () => {
    let element: Element | null = null;
    const listeners: (() => void)[] = [];
    const doc = {
      get fullscreenElement() {
        return element;
      },
      documentElement: {
        requestFullscreen: vi.fn(async () => {
          element = doc.documentElement as unknown as Element;
        }),
      },
      exitFullscreen: vi.fn(async () => void (element = null)),
      addEventListener: (_: string, f: () => void) => listeners.push(f),
    } as unknown as Document;
    const win = domWindow(doc);
    const changes: boolean[] = [];
    win.onChange?.((on) => changes.push(on));

    await win.setFullscreen(true);
    expect(await win.isFullscreen()).toBe(true);
    await win.setFullscreen(false);
    expect(await win.isFullscreen()).toBe(false);
    // Leaving when not full screen does nothing.
    await win.setFullscreen(false);
    expect(doc.exitFullscreen).toHaveBeenCalledTimes(1);
    listeners.forEach((f) => f());
    expect(changes).toEqual([false]);
  });
});
