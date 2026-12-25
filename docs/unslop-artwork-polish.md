# Nexus visual and artwork polish — 25 Dec 2026

Local preview on top of `ee0e77b`; Unslop by Damir Sokolovsky (@heydamir), CC BY 4.0, adapted to the native GPUI layout. No production binary, GitHub branch/tag or personal data modified.

## Direction

- Product: an everyday Warframe reference, collection and farming companion.
- Character: precise, calm, technical.
- World: Orbiter instrumentation and the existing Umbra Glass/IBM Plex typography; original theme and game imagery retained.
- Moments: actual gear/reward artwork and the interactive star chart, rather than generated decoration.
- Signature: quiet gold focus/selection and explicitly dated source snapshots.

## Native audit (isolated QA profile, 1200×780)

The app was visually reviewed in Home, Library, Relics (empty and selected), World, Star Chart, Market (loading/empty state), Collection, Planner, Foundry, Community Builds (loading/empty state), Builder, Cephalon (actual Nova Prime query and result), and Settings. Market and community exact live offer/detail states require current network data; gameplay overlay/OCR are not claimed verified. The test profile contains synthetic local inventory/goals and saved snapshots; they are not shipped or live player account data.

| Pass | Observation and action |
|---|---|
| Spacing | Foundry's full-width global ready banner consumed precious vertical content. Move it to one compact, clickable footer action; Home shows only as many timer columns as items. Library cards keep full art and reduce redundant text reserve. Relic refinement buttons use an even 2-column grid. |
| Color | Existing theme ramps and genuine glass are intentional product identity. Primary hover keeps the solid accent background rather than blending it with a lighter surface. Test primary contrast >= 4.5:1 for all 5 themes. |
| Icons | Align standard nav glyphs to the same 20px box as Foundry SVG, one text role color. No additional decorative icons. |
| Copy | Remove duplicate selection prompts in Collection, Market and Relics. Hide reward-price controls until a relic exists. Source age, locality, unknown prices and original node spellings remain explicit. |
| Typography | Preserve IBM Plex and existing size roles; shorten category tab padding to avoid orphan wrapping. Current local profile names are resolved by exact catalog ID in read-only views. The stored profile is unchanged. |
| Layout | Foundry queue precedes the optional import panel when OCR is off; active review remains visible above the queue. Relic setup and reward analysis share one scroll pane so opening sources doesn't squeeze rewards to zero height. |
| Details | Nav, Library and relic refinement controls expose visible focus and keyboard Enter/Space actions. Cephalon inherited theme now applies to its input; exact inflected Russian result outranks generic components, components carry exact parent names. |
| Visuals | Keep real catalog/provider images; no generated filler. All actual catalog/provider artwork routes into one bounded display pipeline. |
| Motion | Keep existing purposeful 220 ms section/sidebar transition and the performance mode; no new animation loops or decoration. Sidebar animation intentionally retained at user's prior request. |

## Artwork throughput and memory

- Requests driven by actual constructed item-art widgets from the active page, with selected/full-size art and visible library rows prioritized; deduplicated keys, exact source identities, bounded pending queue (96).
- Separate 4 cache probes and 4 download slots; stale work cancelled across navigation and independent image rate gate (350 ms) no longer delays World, Market or catalog metadata. Existing permitted provider/identity rules retained.
- Original bytes preserved. Shared derivatives 384px and 1024px maximum edge in ordinary display path; cached source stamps/aliases reuse derivatives, animated containers are flattened for static catalog art. No repeated direct image downloads in builds/editor details.
- Shared decoded-art working set normally limited to 256 images / 96 MiB; current and previous frame are protected, so limit is soft for one unusually large view. Old decoded images/GPU atlas entries released. 1024 paths cached; disk originals retained.
- Regression fixture 2048×1024 -> 384×192 and 1024×512. The 384px view contains 96.5% fewer decoded pixels than the original, detail 75% fewer; figures are pixel counts, not measured system-wide FPS/RAM improvements. No fabricated timings or all-asset live availability claim.

## QA

Rust 1.101.0 strict Clippy and formatting passed; workspace tests include representative image derivative, alias integrity, cache/remote queue independence, local Cephalon search, profile preservation, theme contrast and layout tests. Three environment-specific/manual tests remain intentionally ignored. Native post-build review recorded separately.

Native post-build verification: default 1200×780 Umbra viewport; Home's elapsed timer row now fills its card and verified names (Рино, Брэйтон) are localized. Library images appeared from the shared cache, scrolling changed visible rows, Russian Nova Prime search returned four real item images and opening Nova Prime showed a full portrait. Relic variants align in two columns; selecting Lith A1 and A2 loaded actual reward art and Market quotes, right-side scroll worked independently and reset after selecting another relic. Foundry queue is visible before disabled OCR. Constructor category buttons fit one row at the tested width, saved frame and rifle portraits and the in-game-style Vitality mod art appeared. Cephalon query “Как получить Нову Прайм?” showed exact equipment first and verified parent-qualified components. Keyboard Tab showed a visible gold focus ring, Enter navigated back to Home. Test window closed normally without saving a build or claiming any item.
Catalogue coverage: 10,755 active entries; 281 map nodes deliberately have no item art; of 10,474 remaining entries, 10,456 carry imageName (4,171 distinct filenames), 18 use existing verified exact aliases/fallbacks. The optional public-art smoke was run and passed all 20 cases (18 exceptional records plus two controls), including real decoding and matching cache key. Full workspace: 257 passed, zero failed, three ignored; one of these ignored tests then separately passed. This is not a test of every live CDN URL or an FPS benchmark. Data-source caveat: some original catalogue text includes raw game placeholders (e.g. Nova Prime passive [CHANCE]); don't invent missing values, separate source-data cleanup from layout polish. Compact 720px, other DPI sizes, gameplay fullscreen overlay and live OCR require dedicated acceptance checks.
