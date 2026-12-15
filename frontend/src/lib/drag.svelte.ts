// The task being dragged, if any. Kept here because browsers hide a drag's
// payload from the element under the pointer until the drop happens.
export const drag = $state<{ taskId: string | null }>({ taskId: null });
