# Market preview — 0.4.0

The item workspace reports public Warframe Market orders, not completed trades. All statistics are computed from the current selected platform, crossplay, status, side, quantity, rank and price filters. Lowest sell and highest buy are kept separate; the sale-price range, median, mean and up to five contiguous histogram buckets represent actual filtered order counts. Unique sellers are deduplicated by reported in-game name and platform; their status is only the status at snapshot retrieval time. A mixed-rank or variant list is not a like-for-like quote. The table keeps both best asks and best bids represented within its 100-row rendering limit and shows the count when truncated. The `/w` operation copies text only and never sends it.

## Data availability

- Market order cache keys still include exact item ID, platform, and crossplay setting. The worker now explicitly marks both cache provenance and whether a further network request is in flight. A forced refresh of a still-young cache no longer incorrectly ends the loading state before the reply. A failed refresh leaves the previous snapshot and its original retrieval timestamp intact. No saved orders means prices are unknown; an empty valid response means no matching orders in that particular snapshot.
- Market catalog (24-hour TTL) and orders (60-second TTL) have independent error/provenance state. The visible source, retrieval age, and stale/failure badge do not claim that a cached or expired snapshot is live. A failed local catalog search is distinguished from upstream refresh failure.
- World overview labels the primary source (WarframeStat.us) plus both retrieval and server age, and distinguishes a cached or stale snapshot from a fetched one. The independent DE cycle fallback remains unchanged. This is not a global network availability assertion, since individual endpoints can fail independently.
- Idle Market clock redraws are reduced to once every five seconds; requests, user interactions and responses still redraw immediately. No perpetual order polling is added.

## Verification

The domain tests cover exact sale buckets (equal prices, zero-sale input, large ranges and both extremes), correct buy/sell counts, distinct online sellers and rank filters. The sync regression test constructs an isolated SQLite cache and checks that a young cached empty-order snapshot emits `cached=true`, `refreshing=false` without a network request. Visual verification of the native GPUI window and real network responses is still required on Windows.
