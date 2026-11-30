// One shortcut recorder, sized for a settings row. The full editor (every
// shortcut, conflicts, preset shortcuts) is ShortcutsSection in
// KeybindsScreen.tsx; this is the single row the General tab shows up front.

import HotkeyRecorder from "../components/HotkeyRecorder";
import WebviewHotkeyRecorder, { usesWebviewCapture } from "../components/WebviewHotkeyRecorder";

export function ShortcutField({
  value,
  onSave,
  saving,
}: {
  value: string;
  onSave: (next: string) => void;
  saving?: boolean;
}) {
  return (
    <div
      aria-disabled={saving ? true : undefined}
      style={{ pointerEvents: saving ? "none" : "auto", opacity: saving ? 0.5 : 1 }}
    >
      {usesWebviewCapture() ? (
        <WebviewHotkeyRecorder value={value} onSave={onSave} />
      ) : (
        <HotkeyRecorder value={value} onSave={onSave} hint={null} />
      )}
    </div>
  );
}
