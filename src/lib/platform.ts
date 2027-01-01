export function isMacPlatform(platform: string = navigator.platform, userAgent: string = navigator.userAgent): boolean {
  return /Mac/i.test(platform) || /Mac OS X|Macintosh/i.test(userAgent);
}

/** Key caps for the capture shortcut, as the user presses it on this OS. */
export function captureShortcutKeys(mac: boolean = isMacPlatform()): string[] {
  return mac ? ["\u2318 Cmd", "\u21e7 Shift", "Space"] : ["Ctrl", "Shift", "Space"];
}
