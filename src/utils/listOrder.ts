/** Reorders an array by moving the item at `from` to index `to` (returns a new array). */
export function reorderItem<T>(items: readonly T[], from: number, to: number): T[] {
  if (
    from === to ||
    from < 0 ||
    to < 0 ||
    from >= items.length ||
    to >= items.length
  ) {
    return [...items];
  }
  const next = [...items];
  const [moved] = next.splice(from, 1);
  next.splice(to, 0, moved);
  return next;
}

/** Moves the item at `idx` by `delta` steps (e.g. -1 up, +1 down). */
export function moveItem<T>(items: readonly T[], idx: number, delta: number): T[] {
  return reorderItem(items, idx, idx + delta);
}

/** Toggles membership of `key` in a hidden-keys list. */
export function toggleHiddenKey(hidden: readonly string[], key: string): string[] {
  return hidden.includes(key)
    ? hidden.filter((x) => x !== key)
    : [...hidden, key];
}

/** Toggles `key` in an ordered pinned-keys list (appends when pinning). */
export function togglePinnedKey(pinned: readonly string[], key: string): string[] {
  return pinned.includes(key)
    ? pinned.filter((x) => x !== key)
    : [...pinned, key];
}

/** Shifts a pinned key earlier/later in the ordered pinned slots list. */
export function movePinnedKey(
  pinned: readonly string[],
  key: string,
  delta: number,
): string[] {
  const idx = pinned.indexOf(key);
  if (idx === -1) return [...pinned];
  return moveItem(pinned, idx, delta);
}
