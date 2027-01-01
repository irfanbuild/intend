/* global window, document */
(function () {
  var boot = window.__intendBoot || {};
  var palette = boot.palette === "mist" || boot.palette === "original" ? boot.palette : "blue";
  var appearance = boot.appearance === "light" || boot.appearance === "dark" ? boot.appearance : "system";
  var scheme = boot.systemScheme;
  var dark =
    appearance === "dark" ||
    (appearance !== "light" &&
      (scheme === "dark" ||
        (scheme !== "light" &&
          window.matchMedia &&
          window.matchMedia("(prefers-color-scheme: dark)").matches)));
  var tokens = dark
    ? {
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
      }
    : {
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
  var chosen = tokens[palette];
  var root = document.documentElement;
  var resolved = dark ? "dark" : "light";
  root.dataset.palette = palette;
  root.dataset.appearance = resolved;
  root.style.colorScheme = resolved;
  root.style.setProperty("--page", chosen.page);
  root.style.setProperty("--paper", chosen.paper);
  root.style.setProperty("--ink", chosen.ink);
  root.style.setProperty("--muted", chosen.muted);
  root.style.setProperty("--action", chosen.action);
  root.style.setProperty("--action-ink", chosen.paper);
  root.style.setProperty("--hairline", chosen.hairline);
  root.style.setProperty("--clay", chosen.clay);
  root.style.setProperty("--clay-bright", chosen.clayBright);
  root.style.setProperty("--soft", chosen.soft);
  root.style.setProperty("--shadow", chosen.shadow);
  root.style.setProperty("--switch-off", chosen.switchOff);
  root.style.setProperty("--switch-knob", dark ? chosen.ink : "#ffffff");
  root.style.setProperty("--danger", dark ? "#e8a09a" : "#9a4844");
  root.style.setProperty("--card-shadow", hexAlpha(chosen.ink, 0.12));
  root.style.setProperty("--overlay", hexAlpha(chosen.ink, 0.28));
  root.style.background = chosen.paper;
  function hexAlpha(hex, alpha) {
    var red = parseInt(hex.slice(1, 3), 16);
    var green = parseInt(hex.slice(3, 5), 16);
    var blue = parseInt(hex.slice(5, 7), 16);
    return "rgba(" + red + ", " + green + ", " + blue + ", " + alpha + ")";
  }
})();
