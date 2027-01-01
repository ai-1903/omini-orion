import { useSyncExternalStore } from "react";

// Create once per tool at module scope. Pending jobs can finish while the view is unmounted.
export function createViewCache<T extends object>(initial: T) {
  let state = initial;
  const listeners = new Set<() => void>();
  const snapshot = () => state;
  function subscribe(listener: () => void) {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  }
  function update(patch: Partial<T>) {
    state = { ...state, ...patch };
    listeners.forEach((notify) => notify());
  }
  return function useView() {
    return [useSyncExternalStore(subscribe, snapshot), update] as const;
  };
}
