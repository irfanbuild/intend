export const RESIZE_DIRECTIONS = [
  "North",
  "South",
  "East",
  "West",
  "NorthEast",
  "NorthWest",
  "SouthEast",
  "SouthWest",
] as const;

export type ResizeDirection = (typeof RESIZE_DIRECTIONS)[number];

export const RESIZE_HANDLES: { direction: ResizeDirection; className: string }[] = [
  { direction: "North", className: "n" },
  { direction: "South", className: "s" },
  { direction: "East", className: "e" },
  { direction: "West", className: "w" },
  { direction: "NorthEast", className: "ne" },
  { direction: "NorthWest", className: "nw" },
  { direction: "SouthEast", className: "se" },
  { direction: "SouthWest", className: "sw" },
];

const CONTROL_SELECTOR = "button, input, textarea, a, select, [role='menu'], [data-no-drag]";

/** True when a header press should start a window drag rather than a control click. */
export function headerDragAllowed(button: number, hitControl: boolean): boolean {
  return button === 0 && !hitControl;
}

export function targetHitsChromeControl(target: EventTarget | null): boolean {
  return target instanceof Element && Boolean(target.closest(CONTROL_SELECTOR));
}
