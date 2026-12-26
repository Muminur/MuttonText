import { useCallback, useEffect, useRef } from "react";
import { usePickerStore } from "@/stores/pickerStore";
import * as api from "@/lib/tauri";
import { getErrorMessage } from "@/lib/errors";

/**
 * Hook to manage picker state and search functionality
 * Provides debounced search and keyboard navigation
 */
export function usePicker() {
  const { setQuery, setResults, setLoading, setError, setSelectedIndex, ...store } =
    usePickerStore();
  const debounceTimerRef = useRef<ReturnType<typeof setTimeout>>();
  // The number of the latest search; answers to older ones are ignored
  const searchRef = useRef(0);

  // Forget the search that is waiting or running
  const cancelSearch = useCallback(() => {
    clearTimeout(debounceTimerRef.current);
    return ++searchRef.current;
  }, []);

  // Debounced search function (150ms)
  const search = useCallback(
    (query: string) => {
      setQuery(query);
      const current = cancelSearch();
      const isCurrent = () => searchRef.current === current;

      debounceTimerRef.current = setTimeout(async () => {
        if (!query.trim()) {
          setResults([]);
          setLoading(false);
          return;
        }

        setLoading(true);
        setError(null);

        try {
          const results = await api.searchCombos(query);
          if (!isCurrent()) return;
          setResults(results);
        } catch (error) {
          if (!isCurrent()) return;
          setError(getErrorMessage(error));
          setResults([]);
        }
        setLoading(false);
      }, 150);
    },
    [cancelSearch, setQuery, setResults, setLoading, setError],
  );

  // Clear search
  const clearSearch = useCallback(() => {
    cancelSearch();
    setQuery("");
    setResults([]);
    setSelectedIndex(0);
    setLoading(false);
  }, [cancelSearch, setQuery, setResults, setSelectedIndex, setLoading]);

  // Get selected combo
  const getSelectedCombo = useCallback(() => {
    return store.results[store.selectedIndex] || null;
  }, [store.results, store.selectedIndex]);

  useEffect(() => () => void cancelSearch(), [cancelSearch]);

  return {
    ...store,
    setQuery,
    setResults,
    setLoading,
    setError,
    setSelectedIndex,
    search,
    clearSearch,
    getSelectedCombo,
  };
}
