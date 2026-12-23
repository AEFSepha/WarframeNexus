# Foundry snapshot experiment (experimental)

## Run

In the standalone Foundry section, use the "Foundry snapshot · experimental" panel.
Choose Ctrl+Alt+F9 or Ctrl+Alt+F10, then explicitly enable the hotkey. Open the
visible Foundry queue in Warframe, focus that game window, and press the selected
hotkey once. Return to Nexus to read the recognized text and any clock-like
time candidates. Verify the item and remaining duration before entering the
existing manual Foundry form. The opt-in is session-only and can be disabled
at any time; restarting Nexus does not automatically enable it.

## Scope and privacy

* The OS registers a single hotkey and waits for WM_HOTKEY. No global keyboard
  hook, screen polling, video stream, simulated game input, process-memory
  reads or code injection.
* The foreground HWND must be visible and its process executable basename
  must match Warframe.x64.exe or Warframe.exe exactly (case-insensitive).
  This queries only Windows process identity metadata. Focus is checked again
  before and after the snapshot. Other active applications are rejected.
* The worker creates one memory DIB and uses PrintWindow with PW_CLIENTONLY
  on the verified window only. There is no desktop-wide fallback. A blank
  frame is rejected. Windows OCR is initialized before capture; if unavailable,
  no screenshot is taken.
* Pixels and recognized text remain in memory; no screenshots, OCR input,
  output, logs, network uploads or saved job updates are created by the module.
  The user may disable the hotkey to clear the displayed result.
* This is a review-only prototype. A clock-like string is not a verified
  countdown and no Foundry/planner mutation occurs. Duplicate detection,
  item catalog matching, exact countdown parsing (including localized units),
  confirmation and deduplicated insertion must be designed/tested before
  enabling any writes.

## Compatibility

Microsoft documents Windows.Media.Ocr as supported for desktop apps with
package identity (MSIX). The current unpackaged Nexus application may fail
initialization or recognition; failures are reported in the panel. Local OCR
language packs must be available. The selected interface language is attempted
first, then Windows profile language. Desktop GPU/windowed/exclusive fullscreen
content can also return black or unsupported frames through PrintWindow.
For production investigate a supported in-process OCR engine for unpackaged
Windows 10/11 and Windows.Graphics.Capture's user-approved window-only capture
if needed. Do not silently downgrade to capturing the whole screen. A test
fixture with actual Warframe-like localized UI samples is needed before
automatically mapping names/timers to catalog IDs.

## References

* https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-printwindow
* https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey
* https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr
* https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrengine

No actual game or private desktop screenshot was captured during development.
