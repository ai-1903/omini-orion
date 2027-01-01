/*
 * Copyright (c) 2026-2027 iCerya
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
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
