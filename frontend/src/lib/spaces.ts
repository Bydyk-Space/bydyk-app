// The colors spaces are marked with. The names are the backend's; what each
// looks like is set in app.css, once for light and once for dark.

import { app } from "./app.svelte.ts";
import type { Color } from "./bindings.ts";

/** Every color, in the order they are handed out to new spaces. */
export const spaceColors: { value: Color; label: string }[] = [
  { value: "slate", label: "Slate" },
  { value: "steel", label: "Steel blue" },
  { value: "sage", label: "Sage" },
  { value: "clay", label: "Clay red" },
  { value: "plum", label: "Plum" },
  { value: "ochre", label: "Ochre" },
  { value: "teal", label: "Teal" },
  { value: "rose", label: "Dusty rose" },
  { value: "olive", label: "Olive" },
  { value: "indigo", label: "Indigo" },
  { value: "terracotta", label: "Terracotta" },
  { value: "mocha", label: "Mocha" },
];

/** The CSS color for one of the space colors. */
export function tone(color: Color): string {
  return `var(--space-${color})`;
}

/** The CSS color of a space, or none for a space that is not there. */
export function spaceTone(spaceId: string): string {
  const space = app.spaces.find((candidate) => candidate.id === spaceId);
  return space ? tone(space.color) : "transparent";
}

/** The first color no space has yet, leaving `exceptId` out of the count. */
export function freeColor(exceptId?: string): Color {
  const taken = new Set(
    app.spaces.filter((space) => space.id !== exceptId).map((space) => space.color),
  );
  return spaceColors.find((option) => !taken.has(option.value))?.value ?? "slate";
}
