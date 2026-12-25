# Cephalon and Star Chart — next local preview

Base: released 0.5.0 + Rust 1.101 strict CI fix (038289f). No publication, no release tag or installer replacement.

## Direction

- Product: local decisions for the Tenno's manual collection, goals and Foundry queue.
- Character: focused, restrained, evidence-first.
- World: Orbiter navigation console, Umbra Glass, IBM Plex Sans, gold accent.
- Moment: one priority action, then verified resource and mission evidence.
- Signature: current source and explicit access/status beside each actionable item.

The existing dashboard remains unchanged; Cephalon is an action-oriented local view rather than a second dashboard or simulated chat. The UI shows expired local Foundry timers (never confirms actual game completion), priority goal issues, and up to three distinct missing leaf items after shared reservations. The amount is the total remaining for all active goals, not an expected farm yield. Click through to the exact goal, acquisition detail, verified chart node, full route planner or Foundry. No cloud model, data upload, new HTTP calls, capture or automatic mutation.

Mission suggestions exclude unmapped, event and Conclave rows, zero-chance sources, locked regions and nodes. Unknown access is explicitly separate and only included if the existing route setting permits it. Region hints are not mission probability. Steel Path never receives Normal-mode tables. Full route and source cards keep rotations and chances in context. The source timestamp is labelled as a saved snapshot, not freshness proof.

The chart has independent All/Open/Unmarked/Locked and matched-events-only filters; the same predicate is used for region highlight and node list. Explicit node navigation resets these filters. Counts describe effective manual availability for the selected mode, not actual game progression. No new topology or inferred drop data.

Remaining: real gameplay validation for overlay and Foundry OCR; additional build mechanics, Market history and target alerts, full profile archive/restore; verified topology/Railjack. The new view is local only and not a general natural-language assistant.
## QA (25 December 2026)

- Rust/Clippy 1.101.0, formatting and strict workspace/all-targets checks successful. Full workspace run: 246 passed, 3 ignored; final desktop rerun: 46 passed, 1 ignored including one additional regression test for duplicate GPUI hover styles across themes. The effective count is 247 passing tests.
- A debug launch exposed a pre-existing duplicate hover style on the shared primary button; factored the base control so each button has one hover style. Follow-up native launch using a separate synthetic profile showed a responsive main window for over five minutes, with first frame logged and no subsequent panic. Test process closed. Detailed visual click-through remains pending because the computer-control approval timed out.
- The synthetic profile contained two different active equipment goals, one elapsed Foundry timer, separate Normal/Steel manual marks, public acquisition tables, and two explicitly synthetic fissures. It was never used as production or shipped. Inventory, goals, Foundry, local builds and mastery hashes stayed identical after startup; SQLite quick_check and foreign_key_check passed.
- Separate debug preview EXE prepared with the clean public 0.5.0 catalogue, no personal data. Main 0.5.0 EXE SHA-256 unchanged (210515F7A815285EF2259106CFB980F9256C79FC6743EE7229FE03F0DFA14F8C). Preview SHA-256 92ECD3BB9AF85333D4A8DAFA3932E8AB2833CD7AE7C95BC9E958E09FF95DEF5A. Neither tag nor GitHub publication changed.
