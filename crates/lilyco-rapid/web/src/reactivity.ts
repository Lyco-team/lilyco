// React subscribes once at the App root with useSyncExternalStore.
export function observe(_subscribe: (listener: () => void) => () => void) {
  return () => {};
}
