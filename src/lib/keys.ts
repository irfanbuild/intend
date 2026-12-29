export function isComposingKey(event: { isComposing?: boolean; keyCode?: number; nativeEvent?: { isComposing?: boolean } }) {
  return Boolean(event.isComposing || event.nativeEvent?.isComposing || event.keyCode === 229);
}

export function trimmed(value: string) {
  return value.trim();
}

export function captureAction(body: string): "return" | "save" {
  return trimmed(body) ? "save" : "return";
}
