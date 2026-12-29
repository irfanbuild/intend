/// <reference types="node" />
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const root = new URL("../../", import.meta.url);
const read = (path: string) => readFileSync(new URL(path, root), "utf8");

// api.ts method name -> Rust command name, read from the invoke() calls.
function apiCommands(): Map<string, string> {
  const full = read("src/api.ts");
  const source = full.slice(full.indexOf("export const api = {"));
  const map = new Map<string, string>();
  for (const match of source.matchAll(/^ {2}(\w+): [\s\S]*?invoke<[^(]*?>\(\s*"(\w+)"/gm)) {
    map.set(match[1], match[2]);
  }
  return map;
}

const kebab = (command: string) => `allow-${command.replace(/_/g, "-")}`;

const windows = [
  { label: "capture", file: "src/windows/Capture.tsx" },
  { label: "companion", file: "src/windows/Companion.tsx" },
  { label: "day", file: "src/windows/Day.tsx" },
  { label: "preferences", file: "src/windows/Preferences.tsx" },
];

// Granted ahead of its UI: the Rust ACL test pins it to the day window.
const reserved: Record<string, string[]> = { day: ["allow-delete-day"] };

function granted(label: string): string[] {
  const capability = JSON.parse(read(`src-tauri/capabilities/${label}.json`)) as {
    permissions: string[];
  };
  return capability.permissions.filter((perm) => perm.startsWith("allow-"));
}

function used(file: string, commands: Map<string, string>): string[] {
  const names = new Set<string>();
  const source = read(file);
  const files = [source];
  for (const text of files) {
    for (const match of text.matchAll(/\bapi\.(\w+)/g)) {
      const command = commands.get(match[1]);
      if (command) names.add(kebab(command));
    }
  }
  return [...names];
}

describe("window capabilities match api.ts use", () => {
  const commands = apiCommands();

  it("finds the commands in api.ts", () => {
    expect(commands.get("saveDraft")).toBe("save_draft");
    expect(commands.get("flushAck")).toBe("flush_ack");
    expect(commands.size).toBeGreaterThan(15);
  });

  for (const { label, file } of windows) {
    it(`${label}: every command it calls is granted`, () => {
      const missing = used(file, commands).filter((perm) => !granted(label).includes(perm));
      expect(missing).toEqual([]);
    });

    it(`${label}: it is granted no command it never calls`, () => {
      const calls = used(file, commands);
      const extra = granted(label).filter(
        (perm) => !calls.includes(perm) && !(reserved[label] ?? []).includes(perm),
      );
      expect(extra).toEqual([]);
    });
  }
});
