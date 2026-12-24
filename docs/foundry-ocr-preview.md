# Foundry snapshot experiment (experimental)

## Run

In the standalone Foundry section, use the "Foundry import · experimental" panel.
Choose Ctrl+Alt+F9 or Ctrl+Alt+F10, then explicitly enable the hotkey. Open the
visible Foundry queue in Warframe, focus that game window, and press the selected
hotkey once. Return to Nexus. Select one exact catalog item and one clock
candidate, verify both against the actual game, then confirm the import. The
clock is interpreted as **remaining** time from the captured timestamp. No write
occurs before confirmation. If the catalog does not have an exact Russian or
English craftable name, use the existing manual form instead. Captures expire
after ten minutes; repeat the snapshot rather than restarting an old countdown.
The opt-in is session-only and can be disabled at any time.

A confirmed import creates a running job in the existing local ledger, or reuses
one existing planned batch of that exact item (including its material snapshot).
It refuses a duplicate running job and multiple planned batches requiring a
manual choice. The transaction uses the existing profile revision check; it
does not change game inventory, local ownership, or goal completion.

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
* Pixels and raw recognized text remain in memory. No screenshots, raw OCR
  logs, or network uploads. Only the explicitly confirmed item ID, remaining
  clock and capture timestamp enter the existing local ledger; disabling the
  hotkey clears the review.
* The title matcher uses full normalized name lines, not fuzzy matches or
  substrings. Clock candidates require H:MM:SS; localized unit-only displays
  are unsupported. The module does not automatically pair item and timer.
  An ambiguous title remains a list of IDs; the user must select explicitly.

## Compatibility

Microsoft documents Windows.Media.Ocr as supported for desktop apps with
package identity (MSIX). The current unpackaged Nexus application may fail
initialization or recognition; failures are reported in the panel. Local OCR
language packs must be available. The selected interface language is attempted
first, then Windows profile language. Desktop GPU/windowed/exclusive fullscreen
content can also return black or unsupported frames through PrintWindow.
For production investigate a supported in-process OCR engine for unpackaged
Windows 10/11 and Windows.Graphics.Capture's user-approved window-only capture
if needed. Do not silently downgrade to capturing the whole screen. A live test with the installed Win32 build and actual game is still required.
Do not treat successful synthetic parser tests as proof of in-game capture.

## References

* https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-printwindow
* https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey
* https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr
* https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrengine

No actual game or private desktop screenshot was captured during development.
