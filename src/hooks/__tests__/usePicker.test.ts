import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, renderHook } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { usePicker } from "../usePicker";
import { usePickerStore } from "../../stores/pickerStore";
import type { Combo } from "../../lib/types";

const found = (id: string) => [{ id } as Combo];
const state = () => usePickerStore.getState();

describe("usePicker", () => {
  /** Finishes the search for a query. */
  let answer: Record<string, { resolve: (combos: Combo[]) => void; reject: (e: unknown) => void }>;

  beforeEach(() => {
    vi.useFakeTimers();
    answer = {};
    state().reset();
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation((_, args) => {
      const { query } = args as { query: string };
      return new Promise((resolve, reject) => (answer[query] = { resolve, reject }));
    });
  });
  afterEach(() => vi.useRealTimers());

  const wait = () => act(() => vi.advanceTimersByTimeAsync(150));

  it("does not search any more after the search was cleared", async () => {
    const { result } = renderHook(() => usePicker());
    act(() => void result.current.search("sig"));
    act(() => result.current.clearSearch());
    await wait();
    expect(invoke).not.toHaveBeenCalled();
  });

  it("ignores results that arrive after the search was cleared", async () => {
    const { result } = renderHook(() => usePicker());
    act(() => void result.current.search("sig"));
    await wait();
    act(() => result.current.clearSearch());
    await act(async () => answer.sig.resolve(found("sig")));
    expect(state()).toMatchObject({ query: "", results: [], loading: false });
  });

  it("ignores the results of an older search", async () => {
    const { result } = renderHook(() => usePicker());
    act(() => void result.current.search("s"));
    await wait();
    act(() => void result.current.search("sig"));
    await wait();
    await act(async () => answer.sig.resolve(found("new")));
    await act(async () => answer.s.resolve(found("old")));
    expect(state()).toMatchObject({ results: found("new"), loading: false });
    await act(async () => answer.s.reject("too late"));
    expect(state().error).toBeNull();
  });

  it("shows the message of a backend error", async () => {
    const { result } = renderHook(() => usePicker());
    act(() => void result.current.search("sig"));
    await wait();
    await act(async () => answer.sig.reject({ code: "INTERNAL_ERROR", message: "No library" }));
    expect(state()).toMatchObject({ error: "No library", loading: false });
  });
});
