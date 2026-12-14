import { describe, expect, it } from "vitest";
import { PrintPrompt } from "./print-prompt.svelte";

const one = [{ id: 1, name: "IMG_1234.JPG" }];

describe("PrintPrompt", () => {
  it("names the photo, or how many", () => {
    const prompt = new PrintPrompt();
    expect(prompt.open).toBe(false);
    prompt.start(one, 2, 99);
    expect(prompt.open).toBe(true);
    expect(prompt.title).toBe("Print IMG_1234.JPG");
    expect(prompt.text).toBe("2");
    prompt.start([...one, { id: 2, name: "b" }, { id: 3, name: "c" }], 1, 99);
    expect(prompt.title).toBe("Print 3 photos");
    prompt.start(one, 2, 99, "Reprint");
    expect(prompt.title).toBe("Reprint IMG_1234.JPG");
    expect(prompt.verb).toBe("Reprint");
    // A print afterwards is a print again.
    prompt.start(one, 2, 99);
    expect(prompt.title).toBe("Print IMG_1234.JPG");
  });

  it("starts within 1 and the maximum", () => {
    const prompt = new PrintPrompt();
    for (const [count, max, text] of [
      [3, 99, "3"],
      [0, 99, "1"],
      [12, 5, "5"],
      [4, 0, "1"],
    ] as const) {
      prompt.start(one, count, max);
      expect(prompt.text, `${count}/${max}`).toBe(text);
    }
  });

  it("steps with the arrows, clamped", () => {
    const prompt = new PrintPrompt();
    prompt.start(one, 1, 3);
    for (const [key, text] of [
      ["ArrowDown", "1"],
      ["ArrowUp", "2"],
      ["ArrowUp", "3"],
      ["ArrowUp", "3"],
      ["ArrowDown", "2"],
    ] as const) {
      expect(prompt.key(key)).toBe("handled");
      expect(prompt.text, key).toBe(text);
    }
    // From an invalid entry, up starts at 1 and down stays at 1.
    prompt.input("x");
    prompt.step(-1);
    expect(prompt.text).toBe("1");
    prompt.input("");
    prompt.step(1);
    expect(prompt.text).toBe("1");
  });

  it("takes typed digits; too many becomes the maximum, others are refused", () => {
    const prompt = new PrintPrompt();
    prompt.start(one, 1, 20);
    for (const [typed, text, count] of [
      ["7", "7", 7],
      [" 12 ", " 12 ", 12],
      ["45", "20", 20],
      ["0", "0", null],
      ["", "", null],
      ["3a", "3a", null],
      ["-2", "-2", null],
      ["2.5", "2.5", null],
    ] as const) {
      prompt.input(typed);
      expect(prompt.text, typed).toBe(text);
      expect(prompt.count, typed).toBe(count);
      expect(prompt.error === null, typed).toBe(count !== null);
    }
    expect(prompt.error).toBe("Type a number of copies from 1 to 20.");
    expect(prompt.key("5")).toBe("type");
  });

  it("Enter prints the count chosen, only when it is valid", () => {
    const prompt = new PrintPrompt();
    prompt.start(one, 2, 99);
    prompt.input("");
    expect(prompt.key("Enter")).toBe("print");
    expect(prompt.finish()).toBeNull();
    expect(prompt.open).toBe(true);

    prompt.input("3");
    expect(prompt.finish()).toEqual({
      targets: one,
      copies: 3,
      rejectRest: false,
    });
    expect(prompt.open).toBe(false);
  });

  it("Esc cancels", () => {
    const prompt = new PrintPrompt();
    prompt.start(one, 2, 99);
    expect(prompt.key("Escape")).toBe("cancel");
    prompt.cancel();
    expect(prompt.open).toBe(false);
    expect(prompt.finish()).toBeNull();
  });

  it("offers rejecting the rest only when asked, R toggles it", () => {
    const prompt = new PrintPrompt();
    prompt.start(one, 1, 99);
    expect(prompt.rejectOffered).toBe(false);
    expect(prompt.key("r")).toBe("type");
    expect(prompt.finish()?.rejectRest).toBe(false);

    prompt.start(one, 1, 99, "Print", true);
    expect(prompt.rejectOffered).toBe(true);
    expect(prompt.rejectRest).toBe(true);
    expect(prompt.key("r")).toBe("handled");
    expect(prompt.finish()?.rejectRest).toBe(false);

    prompt.start(one, 1, 99, "Print", false);
    expect(prompt.key("R")).toBe("handled");
    expect(prompt.finish()?.rejectRest).toBe(true);
  });
});
