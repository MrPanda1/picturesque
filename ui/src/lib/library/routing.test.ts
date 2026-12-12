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
  };
}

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
      restored: "C:\\Review\\IMG_1.JPG",
      photo_id: 9,
      consumed: [],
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
});
