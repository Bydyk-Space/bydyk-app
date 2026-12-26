// Tags and their colors. The color names are the backend's; what each looks
// like is set in app.css, once for light and once for dark.

import { app } from "./app.svelte.ts";
import type { Color, Tag } from "./bindings.ts";

/** Every color, in the order they are handed out to new tags. */
export const tagColors: { value: Color; label: string }[] = [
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

/** The CSS color for one of the tag colors. */
export function tone(color: Color): string {
  return `var(--tag-${color})`;
}

/** The tags of a space, in its order. */
export function tagsOf(spaceId: string): Tag[] {
  return app.spaces.find((space) => space.id === spaceId)?.tags ?? [];
}

/** The tags with these ids, in the order given; ids of tags that are gone are skipped. */
export function findTags(ids: string[]): Tag[] {
  const all = app.spaces.flatMap((space) => space.tags);
  return ids.flatMap((id) => all.find((tag) => tag.id === id) ?? []);
}

/** "Work, Urgent": the names of these tags, for labels and tooltips. */
export function tagNames(ids: string[]): string {
  return findTags(ids)
    .map((tag) => tag.name)
    .join(", ");
}

/**
 * The tags' names to show beside the space's name: none when the only tag
 * is the one named after the space, which would say the same thing twice.
 */
export function tagNamesBeside(spaceName: string, ids: string[]): string {
  const names = findTags(ids).map((tag) => tag.name);
  return names.length === 1 && names[0] === spaceName ? "" : names.join(", ");
}

/**
 * A CSS background that shows these tags' colors side by side in equal
 * parts: one plain color for one tag, hard-edged stripes for several.
 */
export function stripe(ids: string[]): string {
  const tones = findTags(ids).map((tag) => tone(tag.color));
  if (tones.length === 0) return "var(--tag-off)";
  if (tones.length === 1) return tones[0] ?? "";
  const share = 100 / tones.length;
  const stops = tones.map((color, index) => `${color} ${index * share}% ${(index + 1) * share}%`);
  return `linear-gradient(to right, ${stops.join(", ")})`;
}

/**
 * The inline style of a round box that wears these tags' colors: filled, or
 * only outlined. An outline in several colors is drawn as a striped box
 * with the page's own color laid over its inside.
 */
export function dotStyle(ids: string[], filled: boolean): string {
  const stripes = stripe(ids);
  if (!stripes.startsWith("linear-gradient")) {
    return `border-color: ${stripes}; background: ${filled ? stripes : "transparent"}`;
  }
  const inside = "linear-gradient(var(--background), var(--background)) padding-box";
  return `border-color: transparent; background: ${filled ? "" : `${inside}, `}${stripes} border-box`;
}

/** What a new task or event in the space starts with: the space's first tag. */
export function startingTags(spaceId: string): string[] {
  return tagsOf(spaceId)
    .slice(0, 1)
    .map((tag) => tag.id);
}

/** The first color no tag has yet. */
export function freeColor(): Color {
  const taken = new Set(app.spaces.flatMap((space) => space.tags).map((tag) => tag.color));
  return tagColors.find((option) => !taken.has(option.value))?.value ?? "slate";
}
