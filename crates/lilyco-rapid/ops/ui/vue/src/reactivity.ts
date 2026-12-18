import { ref } from "vue";

export function observe(subscribe: (listener: () => void) => () => void) {
  const revision = ref(0);
  subscribe(() => { revision.value++; });
  return () => revision.value;
}
