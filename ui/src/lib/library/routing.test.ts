import { describe, expect, it, vi } from "vitest";
import { ApiError } from "../api/error";
import { Routing, type RoutingApi } from "./routing.svelte";

const targets = [
  { id: 1, name: "IMG_1.JPG" },
  { id: 2, name: "IMG_2.JPG" },
  { id: 3, name: "IMG_3.JPG" },
];

function api(failOn?: number) {
  return {
    rejectPhoto: vi.fn<RoutingApi["rejectPhoto"]>(async (id) => {
      if (id === failOn)
        throw new ApiError(
          "routing_failed",
          "Could not reject IMG_2.JPG: it is in use. It is still in Review.",
        );
      return { operation: id, file_name: `${id}` };
    }),
    undoLast: vi.fn<RoutingApi["undoLast"]>(async () => null),
    printPhoto: vi.fn<RoutingApi["printPhoto"]>(async (id, copies) => {
      if (id === failOn)
        throw new ApiError(
          "print_incomplete",
          "1 of 3 copies of IMG_2.JPG reached the Print folder.",
        );
      return {
        operation: id,
        file_names: Array.from({ length: copies }, (_, i) => `${id}_${i}`),
        completed_name: `${id}`,
        rejected: [],
        not_rejected: null,
      };
    }),
    reprintPhoto: vi.fn<RoutingApi["reprintPhoto"]>(async (op, copies) => {
      if (op === failOn)
        throw new ApiError(
          "routing_failed",
          "IMG_1.JPG is no longer in the Completed folder; it cannot be reprinted.",
        );
      return {
        operation: 50,
        file_names: Array.from({ length: copies }, (_, i) => `r_${i}`),
        completed_name: "IMG_1.JPG",
        rejected: [],
        not_rejected: null,
      };
    }),
    openOperations: vi.fn<RoutingApi["openOperations"]>(async () => [
      unfinished,
    ]),
    recoveryReport: vi.fn<RoutingApi["recoveryReport"]>(async () => []),
    resolveOperation: vi.fn<RoutingApi["resolveOperation"]>(async (op) => ({
      operation: op,
      file_names: [],
      completed_name: null,
      consumed: ["IMG_2_001.JPG"],
    })),
  };
}

const unfinished = {
  operation: 7,
  kind: "print" as const,
  state: "attention" as const,
  photo_name: "IMG_2.JPG",
  reprint: false,
  copies: 3,
  delivered: 1,
  error: "1 of 3 copies of IMG_2.JPG reached the Print folder.",
};

describe("Routing", () => {
  it("rejects each photo in turn and stops at the first failure", async () => {
    const backend = api(2);
    const routing = new Routing(backend);

    expect(await routing.reject(targets, false)).toEqual([1]);

    expect(backend.rejectPhoto).toHaveBeenCalledTimes(2);
    expect(routing.message).toEqual({
      text: "Could not reject IMG_2.JPG: it is in use. It is still in Review. 1 more not rejected.",
      error: true,
    });
    expect(routing.busy).toBe(false);
  });

  it("asks first when confirmation is on", async () => {
    const backend = api();
    const routing = new Routing(backend);

    expect(await routing.reject(targets.slice(0, 1), true)).toEqual([]);
    expect(routing.question).toBe("Reject IMG_1.JPG?");
    expect(await routing.answer(false)).toEqual([]);
    expect(backend.rejectPhoto).not.toHaveBeenCalled();

    await routing.reject(targets, true);
    expect(routing.question).toBe("Reject 3 photos?");
    expect(await routing.answer(true)).toEqual([1, 2, 3]);
    expect(routing.confirming).toBeNull();
  });

  it("says when there is nothing to undo, and shows undo errors", async () => {
    const backend = api();
    const routing = new Routing(backend);

    expect(await routing.undo()).toBeNull();
    expect(routing.message).toEqual({ text: "Nothing to undo.", error: false });

    backend.undoLast.mockRejectedValueOnce(
      new ApiError(
        "routing_failed",
        "IMG_1.JPG is no longer in the Reject folder",
      ),
    );
    expect(await routing.undo()).toBeNull();
    expect(routing.message?.error).toBe(true);

    const undone = {
      operation: 5,
      kind: "reject" as const,
      reprint: false,
      restored: "C:\\Review\\IMG_1.JPG",
      photo_id: 9,
      consumed: [],
      batch_restored: [],
    };
    backend.undoLast.mockResolvedValueOnce(undone);
    expect(await routing.undo()).toEqual(undone);
    expect(routing.message?.text).toBe("IMG_1.JPG is back in Review.");

    backend.undoLast.mockResolvedValueOnce({
      ...undone,
      restored: "/shoot/day1/IMG_1.JPG",
      photo_id: null,
    });
    await routing.undo();
    expect(routing.message?.text).toBe("IMG_1.JPG is back in /shoot/day1.");
  });

  it("prints each photo and says how many copies went", async () => {
    const backend = api();
    const routing = new Routing(backend);

    expect(await routing.print(targets.slice(0, 1), 3)).toEqual([1]);
    expect(backend.printPhoto).toHaveBeenCalledWith(1, 3, false);
    expect(routing.message?.text).toBe("Sent 3 copies of IMG_1.JPG to Print.");

    await routing.print(targets.slice(0, 1), 1);
    expect(routing.message?.text).toBe("Sent 1 copy of IMG_1.JPG to Print.");
    expect(await routing.print(targets, 1)).toEqual([1, 2, 3]);
    expect(routing.message?.text).toBe("Printed 3 photos.");
  });

  it("asks what to do with a print that stopped halfway", async () => {
    const backend = api(2);
    const routing = new Routing(backend);

    expect(await routing.print(targets, 3)).toEqual([1]);
    expect(routing.message?.text).toContain("1 more not printed.");
    expect(routing.unfinished).toEqual(unfinished);

    expect(await routing.resolve("cancel")).toBe(true);
    expect(backend.resolveOperation).toHaveBeenCalledWith(7, "cancel");
    expect(routing.unfinished).toBeNull();
    expect(routing.message?.text).toBe(
      "Cancelled printing IMG_2.JPG; it is still in Review. Already taken by the printer: IMG_2_001.JPG.",
    );
  });

  it("says what recovery did and offers to dismiss a reject fixed by hand", async () => {
    const backend = api();
    const stuck = {
      ...unfinished,
      operation: 9,
      kind: "reject" as const,
      copies: null,
      delivered: 0,
      error: "IMG_1.JPG was not found.",
    };
    backend.recoveryReport.mockResolvedValueOnce([
      "Finished rejecting IMG_3.JPG after an unexpected stop.",
    ]);
    backend.openOperations.mockResolvedValueOnce([stuck]);
    const routing = new Routing(backend);

    await routing.check();

    expect(routing.message?.text).toBe(
      "Finished rejecting IMG_3.JPG after an unexpected stop.",
    );
    expect(routing.unfinished).toEqual(stuck);
    expect(await routing.resolve("dismiss")).toBe(true);
    expect(backend.resolveOperation).toHaveBeenCalledWith(9, "dismiss");
    expect(routing.unfinished).toBeNull();
  });

  it("explains an undone print whose copies were taken", async () => {
    const backend = api();
    const routing = new Routing(backend);
    backend.undoLast.mockResolvedValueOnce({
      operation: 8,
      kind: "print",
      reprint: false,
      restored: "C:\\Review\\IMG_1.JPG",
      photo_id: 3,
      consumed: ["IMG_1_001.JPG", "IMG_1_002.JPG"],
      batch_restored: [],
    });

    await routing.undo();

    expect(routing.message?.text).toBe(
      "Undid printing IMG_1.JPG; it is back in Review. 2 copies were already taken by the printer and could not be removed: IMG_1_001.JPG, IMG_1_002.JPG.",
    );
  });

  it("reprints, and says so on undo and when a reprint stopped", async () => {
    const backend = api(14);
    const routing = new Routing(backend);

    expect(await routing.reprint({ operation: 7, name: "IMG_1.JPG" }, 2)).toBe(
      true,
    );
    expect(backend.reprintPhoto).toHaveBeenCalledWith(7, 2);
    expect(routing.message?.text).toBe(
      "Sent 2 copies of IMG_1.JPG to Print again.",
    );
    expect(await routing.reprint({ operation: 14, name: "IMG_1.JPG" }, 1)).toBe(
      false,
    );
    expect(routing.message).toEqual({
      text: "IMG_1.JPG is no longer in the Completed folder; it cannot be reprinted.",
      error: true,
    });

    backend.undoLast.mockResolvedValueOnce({
      operation: 9,
      kind: "print",
      reprint: true,
      restored: "C:\\Completed\\IMG_1.JPG",
      photo_id: null,
      consumed: ["IMG_1_003.JPG"],
      batch_restored: [],
    });
    await routing.undo();
    expect(routing.message?.text).toBe(
      "Undid reprinting IMG_1.JPG; its copies were removed from Print. 1 copy was already taken by the printer and could not be removed: IMG_1_003.JPG.",
    );

    backend.openOperations.mockResolvedValueOnce([
      { ...unfinished, reprint: true },
    ]);
    await routing.check();
    backend.resolveOperation.mockResolvedValueOnce({
      operation: 7,
      file_names: [],
      completed_name: null,
      consumed: [],
    });
    await routing.resolve("cancel");
    expect(routing.message?.text).toBe(
      "Cancelled reprinting IMG_2.JPG; it is still in Completed.",
    );
  });

  it("rejects the rest of the series only when printing one photo", async () => {
    const backend = api();
    backend.printPhoto.mockImplementation(async (id, copies, rest) => ({
      operation: id,
      file_names: Array.from({ length: copies }, (_, i) => `${id}_${i}`),
      completed_name: `${id}`,
      rejected: rest ? ["IMG_2.JPG", "IMG_3.JPG"] : [],
      not_rejected: null,
    }));
    const routing = new Routing(backend);

    await routing.print(targets.slice(0, 1), 1, true);
    expect(backend.printPhoto).toHaveBeenLastCalledWith(1, 1, true);
    expect(routing.message?.text).toBe(
      "Sent 1 copy of IMG_1.JPG to Print. Rejected 2 other photos of its series.",
    );

    await routing.print(targets.slice(0, 2), 1, true);
    expect(backend.printPhoto).toHaveBeenLastCalledWith(2, 1, false);
  });

  it("says when one Undo brought back the rest of the series", async () => {
    const backend = api();
    backend.undoLast.mockResolvedValueOnce({
      operation: 9,
      kind: "print",
      reprint: false,
      restored: "C:\\Review\\IMG_1.JPG",
      photo_id: 9,
      consumed: [],
      batch_restored: ["C:\\Review\\IMG_2.JPG"],
    });
    const routing = new Routing(backend);
    await routing.undo();
    expect(routing.message?.text).toBe(
      "Undid printing IMG_1.JPG; it is back in Review, with 1 other photo of its series.",
    );
  });
});
