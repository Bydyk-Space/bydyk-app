// What is being dragged, if anything. Kept here because browsers hide a
// drag's payload from the element under the pointer until the drop happens.
export const drag = $state<{
  taskId: string | null;
  /** The task is dragged from the day set to work on it, so that is what moves. */
  planned: boolean;
  spaceId: string | null;
}>({
  taskId: null,
  planned: false,
  spaceId: null,
});
