export type Palette = "blue" | "mist" | "original";
export type Appearance = "system" | "light" | "dark";
export type ResolvedAppearance = "light" | "dark";

export const PALETTES: { id: Palette; label: string }[] = [
  { id: "blue", label: "Pale blue" },
  { id: "mist", label: "Mist grey" },
  { id: "original", label: "Original sage" },
];

export const APPEARANCES: Appearance[] = ["system", "light", "dark"];

export type Tokens = {
  page: string;
  paper: string;
  ink: string;
  muted: string;
  action: string;
  hairline: string;
  clay: string;
  clayBright: string;
  soft: string;
  shadow: string;
  switchOff: string;
};

const TOKENS: Record<Palette, Tokens> = {
  original: {
    page: "#edf0ea",
    paper: "#fffefa",
    ink: "#233b34",
    muted: "#5b6b64",
    action: "#2c5547",
    hairline: "#e5e8e2",
    clay: "#d47543",
    clayBright: "#e39a72",
    soft: "#ebefe9",
    shadow: "0 18px 50px rgba(35, 59, 52, 0.16)",
    switchOff: "#bbc2bb",
  },
  mist: {
    page: "#f2f3f4",
    paper: "#fdfdfe",
    ink: "#303740",
    muted: "#616b75",
    action: "#505c68",
    hairline: "#e5e8eb",
    clay: "#a1adb9",
    clayBright: "#c0c8d0",
    soft: "#e9ebee",
    shadow: "0 18px 50px rgba(48, 55, 64, 0.16)",
    switchOff: "#bec5cc",
  },
  blue: {
    page: "#eef4f8",
    paper: "#fcfdff",
    ink: "#293c4e",
    muted: "#5a6e80",
    action: "#4f6f8b",
    hairline: "#e1e9f0",
    clay: "#8eacc3",
    clayBright: "#b7d0e0",
    soft: "#e8eff5",
    shadow: "0 18px 50px rgba(38, 57, 75, 0.16)",
    switchOff: "#bccbd7",
  },
};

const DARK_TOKENS: Record<Palette, Tokens> = {
  original: {
    page: "#121916",
    paper: "#1a2420",
    ink: "#e6efe9",
    muted: "#a3b5ac",
    action: "#8fbfad",
    hairline: "#2a3832",
    clay: "#e39a72",
    clayBright: "#f0b392",
    soft: "#24302b",
    shadow: "0 18px 50px rgba(0, 8, 6, 0.45)",
    switchOff: "#3d4d46",
  },
  mist: {
    page: "#16181b",
    paper: "#1e2126",
    ink: "#eceef1",
    muted: "#a8b0b8",
    action: "#b4c0cb",
    hairline: "#2e333a",
    clay: "#9aa6b2",
    clayBright: "#c0c8d0",
    soft: "#282c32",
    shadow: "0 18px 50px rgba(0, 0, 0, 0.45)",
    switchOff: "#454c54",
  },
  blue: {
    page: "#141c26",
    paper: "#1b2533",
    ink: "#e6eef6",
    muted: "#a3b6c6",
    action: "#8eb6d4",
    hairline: "#2c3b4c",
    clay: "#7eabc8",
    clayBright: "#a9cce0",
    soft: "#243244",
    shadow: "0 18px 50px rgba(0, 8, 16, 0.45)",
    switchOff: "#3d5163",
  },
};

let activePalette: Palette = "blue";
let activeAppearance: Appearance = "system";
let nativeScheme: ResolvedAppearance | null = null;
let media: MediaQueryList | null = null;

export function normalizePalette(value: string | null | undefined): Palette {
  if (value === "mist" || value === "original" || value === "blue") return value;
  return "blue";
}

export function normalizeAppearance(value: string | null | undefined): Appearance {
  if (value === "light" || value === "dark" || value === "system") return value;
  return "system";
}

export function resolveAppearance(
  value: string | null | undefined,
  prefersDark: boolean,
): ResolvedAppearance {
  const appearance = normalizeAppearance(value);
  if (appearance === "system") return prefersDark ? "dark" : "light";
  return appearance;
}

export function tokensFor(
  palette: string | null | undefined,
  resolved: ResolvedAppearance,
): Tokens {
  const id = normalizePalette(palette);
  return resolved === "dark" ? DARK_TOKENS[id] : TOKENS[id];
}

function prefersDarkScheme(): boolean {
  if (nativeScheme === "dark") return true;
  if (nativeScheme === "light") return false;
  return typeof window !== "undefined" && !!window.matchMedia?.("(prefers-color-scheme: dark)").matches;
}

function paint() {
  if (typeof document === "undefined") return;
  const resolved = resolveAppearance(activeAppearance, prefersDarkScheme());
  const tokens = tokensFor(activePalette, resolved);
  const root = document.documentElement;
  root.dataset.palette = activePalette;
  root.dataset.appearance = resolved;
  root.style.colorScheme = resolved;
  root.style.setProperty("--page", tokens.page);
  root.style.setProperty("--paper", tokens.paper);
  root.style.setProperty("--ink", tokens.ink);
  root.style.setProperty("--muted", tokens.muted);
  root.style.setProperty("--action", tokens.action);
  root.style.setProperty("--action-ink", tokens.paper);
  root.style.setProperty("--hairline", tokens.hairline);
  root.style.setProperty("--clay", tokens.clay);
  root.style.setProperty("--clay-bright", tokens.clayBright);
  root.style.setProperty("--soft", tokens.soft);
  root.style.setProperty("--shadow", tokens.shadow);
  root.style.setProperty("--switch-off", tokens.switchOff);
  root.style.setProperty("--switch-knob", resolved === "dark" ? tokens.ink : "#ffffff");
  root.style.setProperty("--danger", resolved === "dark" ? "#e8a09a" : "#9a4844");
  root.style.setProperty("--card-shadow", hexAlpha(tokens.ink, 0.12));
  root.style.setProperty("--overlay", hexAlpha(tokens.ink, 0.28));
}

function hexAlpha(hex: string, alpha: number): string {
  const red = Number.parseInt(hex.slice(1, 3), 16);
  const green = Number.parseInt(hex.slice(3, 5), 16);
  const blue = Number.parseInt(hex.slice(5, 7), 16);
  return `rgba(${red}, ${green}, ${blue}, ${alpha})`;
}

function ensureMediaListener() {
  if (media || typeof window === "undefined" || !window.matchMedia) return;
  media = window.matchMedia("(prefers-color-scheme: dark)");
  const onChange = () => {
    if (activeAppearance === "system") paint();
  };
  media.addEventListener("change", onChange);
}

export function applyTheme(
  palette: string | null | undefined,
  appearance: string | null | undefined,
  systemScheme?: string | null,
) {
  activePalette = normalizePalette(palette);
  activeAppearance = normalizeAppearance(appearance);
  if (systemScheme === "light" || systemScheme === "dark") nativeScheme = systemScheme;
  else if (systemScheme === "") nativeScheme = null;
  ensureMediaListener();
  paint();
}
