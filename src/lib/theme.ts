export type Palette = "blue" | "mist" | "original";

export const PALETTES: { id: Palette; label: string }[] = [
  { id: "blue", label: "Pale blue" },
  { id: "mist", label: "Mist grey" },
  { id: "original", label: "Original sage" },
];

type Tokens = {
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
    muted: "#626c76",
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
    muted: "#5e7284",
    action: "#4f6f8b",
    hairline: "#e1e9f0",
    clay: "#8eacc3",
    clayBright: "#b7d0e0",
    soft: "#e8eff5",
    shadow: "0 18px 50px rgba(38, 57, 75, 0.16)",
    switchOff: "#bccbd7",
  },
};

export function normalizePalette(value: string | null | undefined): Palette {
  if (value === "mist" || value === "original" || value === "blue") return value;
  return "blue";
}

export function applyPalette(value: string | null | undefined) {
  const palette = normalizePalette(value);
  const tokens = TOKENS[palette];
  const root = document.documentElement;
  root.dataset.palette = palette;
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
}
