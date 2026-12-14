import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import ActionBar from "./ActionBar.svelte";
import { Copies } from "./copies.svelte";
import PrintDialog from "./PrintDialog.svelte";
import { PrintPrompt } from "./print-prompt.svelte";

afterEach(cleanup);

function show(over: Record<string, unknown> = {}) {
  const copies = new Copies();
  copies.configure(1, 3);
  const props = {
    copies,
    targets: 1,
    onprint: vi.fn(),
    onreject: vi.fn(),
    onundo: vi.fn(),
    ...over,
  };
  render(ActionBar, props);
  return props;
}

describe("ActionBar", () => {
  it("labels Print with the copies, singular for one, and shows the keys", async () => {
    const { copies } = show();
    const print = screen.getByTestId("action-print");
    expect(print).toHaveTextContent("Print 1 copyP");
    expect(screen.getByTestId("action-reject")).toHaveTextContent("RejectX");
    expect(screen.getByTestId("action-undo")).toHaveTextContent("UndoU");
    expect(screen.getByText("Copies:")).toBeInTheDocument();

    await fireEvent.click(screen.getByTestId("copies-more"));
    expect(copies.count).toBe(2);
    expect(print).toHaveTextContent("Print 2 copies");
    expect(screen.getByTestId("copy-count")).toHaveTextContent("2");
    await fireEvent.click(screen.getByTestId("copies-more"));
    // At the maximum (3) + is off; at 1, − is.
    expect(screen.getByTestId("copies-more")).toBeDisabled();
    await fireEvent.click(screen.getByTestId("copies-less"));
    await fireEvent.click(screen.getByTestId("copies-less"));
    expect(copies.count).toBe(1);
    expect(screen.getByTestId("copies-less")).toBeDisabled();
  });

  it("says how many photos when several are selected", () => {
    show({ targets: 3 });
    expect(screen.getByTestId("action-print")).toHaveTextContent(
      "Print 1 copy each (3 photos)",
    );
    expect(screen.getByTestId("action-reject")).toHaveTextContent(
      "Reject 3 photos",
    );
  });

  it("calls the same actions as the keys", async () => {
    const props = show();
    await fireEvent.click(screen.getByTestId("action-print"));
    await fireEvent.click(screen.getByTestId("action-reject"));
    await fireEvent.click(screen.getByTestId("action-undo"));
    expect(props.onprint).toHaveBeenCalledOnce();
    expect(props.onreject).toHaveBeenCalledOnce();
    expect(props.onundo).toHaveBeenCalledOnce();
  });

  it("is off with a reason when nothing is selected or a folder is missing", () => {
    for (const [over, print, reject, undo] of [
      [{ targets: 0 }, "Select a photo first.", "Select a photo first.", true],
      [
        { printBlocked: "Set the Print folder in Settings first." },
        "Set the Print folder in Settings first.",
        null,
        true,
      ],
      [
        { rejectBlocked: "Set the Reject folder in Settings first." },
        null,
        "Set the Reject folder in Settings first.",
        true,
      ],
      [{ busy: true }, "Working…", "Working…", false],
    ] as const) {
      show(over);
      const why = (id: string) =>
        screen.getByTestId(id).parentElement!.getAttribute("title");
      const label = JSON.stringify(over);
      expect(
        screen.getByTestId("action-print").hasAttribute("disabled"),
        label,
      ).toBe(print !== null);
      expect(
        screen.getByTestId("action-reject").hasAttribute("disabled"),
        label,
      ).toBe(reject !== null);
      expect(
        screen.getByTestId("action-undo").hasAttribute("disabled"),
        label,
      ).toBe(!undo);
      if (print) expect(why("action-print"), label).toBe(print);
      if (reject) expect(why("action-reject"), label).toBe(reject);
      cleanup();
    }
  });
});

describe("PrintDialog", () => {
  function open() {
    const prompt = new PrintPrompt();
    prompt.start([{ id: 1, name: "IMG_1234.JPG" }], 2, 99);
    const onprint = vi.fn(() => prompt.finish());
    render(PrintDialog, { prompt, onprint });
    return { prompt, onprint, field: screen.getByTestId("print-prompt-count") };
  }

  it("focuses the count, selected, and prints with Enter", async () => {
    const { onprint, field } = open();
    expect(screen.getByTestId("print-prompt-title")).toHaveTextContent(
      "Print IMG_1234.JPG",
    );
    expect(field).toHaveFocus();
    expect(field).toHaveValue("2");
    const input = field as HTMLInputElement;
    expect([input.selectionStart, input.selectionEnd]).toEqual([0, 1]);

    await fireEvent.keyDown(field, { key: "ArrowUp" });
    expect(field).toHaveValue("3");
    expect(screen.getByTestId("print-prompt-yes")).toHaveTextContent(
      "Print 3 copies",
    );
    await fireEvent.keyDown(field, { key: "Enter" });
    expect(onprint).toHaveReturnedWith({
      targets: [{ id: 1, name: "IMG_1234.JPG" }],
      copies: 3,
      rejectRest: false,
    });
  });

  it("shows a wrong count inline and does not print it", async () => {
    const { field } = open();
    await fireEvent.input(field, { target: { value: "0" } });
    expect(screen.getByTestId("print-prompt-hint")).toHaveTextContent(
      "Type a number of copies from 1 to 99.",
    );
    expect(field).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByTestId("print-prompt-yes")).toBeDisabled();
    await fireEvent.input(field, { target: { value: "150" } });
    expect(field).toHaveValue("99");
  });

  it("cancels with Esc, and keeps every key from the shortcuts behind", async () => {
    const { prompt, field } = open();
    const behind = vi.fn();
    window.addEventListener("keydown", behind);
    try {
      for (const key of ["p", "x", "u", "+", "-", "5", " ", "ArrowLeft"]) {
        await fireEvent.keyDown(field, { key });
        await fireEvent.keyDown(document.body, { key });
      }
      expect(behind).not.toHaveBeenCalled();
      await fireEvent.keyDown(field, { key: "Escape" });
      expect(prompt.open).toBe(false);
    } finally {
      window.removeEventListener("keydown", behind);
    }
  });

  it("offers rejecting the rest of the series, ticked from the setting", async () => {
    const prompt = new PrintPrompt();
    prompt.start([{ id: 1, name: "IMG_1234.JPG" }], 1, 99, "Print", true);
    const onprint = vi.fn(() => prompt.finish());
    render(PrintDialog, { prompt, onprint });
    const box = screen.getByTestId("print-prompt-reject-rest");
    expect(box).toBeChecked();
    await fireEvent.click(box);
    expect(box).not.toBeChecked();
    await fireEvent.keyDown(screen.getByTestId("print-prompt-count"), {
      key: "r",
    });
    expect(box).toBeChecked();
    await fireEvent.keyDown(screen.getByTestId("print-prompt-count"), {
      key: "Enter",
    });
    expect(onprint).toHaveReturnedWith(
      expect.objectContaining({ rejectRest: true }),
    );
  });

  it("does not offer it outside a series", () => {
    open();
    expect(screen.queryByTestId("print-prompt-reject-rest")).toBeNull();
  });
});
