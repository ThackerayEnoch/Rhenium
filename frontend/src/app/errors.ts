import { ref } from 'vue';

/** Holds a sanitized route/render error state without exposing raw exception details to users. */
export const appError = ref(false);
