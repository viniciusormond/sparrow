# Upstream Sync Guide

This is a fork of [JeroenGar/sparrow](https://github.com/JeroenGar/sparrow) with Vextil-specific features.

## Remotes

- `origin` — `viniciusormond/sparrow` (this fork)
- `upstream` — `JeroenGar/sparrow` (original)

## Vextil-Specific Features (Patches)

These features are NOT in the upstream and must be preserved during syncs:

1. **`-m` CLI arg** — Min separation distance between items, with container border offset compensation
2. **`-d` CLI arg** — Target density for early termination of exploration phase
3. **`--max-strip-width` CLI arg** — Multi-bin mode for garment/fabric cutting (FFD strategy)
4. **Container border offset** — Expands container bbox in CollisionTracker to avoid penalizing items near borders

## Branch Strategy

- `main` — Production branch with all Vextil patches applied
- `upstream-tracking` — Mirror of upstream/main (never modified manually)

## Sync Procedure

```bash
# 1. Fetch upstream changes
git fetch upstream

# 2. Update the tracking branch
git checkout upstream-tracking
git merge upstream/main   # should always fast-forward

# 3. Rebase Vextil patches onto updated upstream
git checkout main
git rebase upstream-tracking

# 4. Resolve any conflicts, then build and test
cargo build --release
cargo test

# 5. Copy updated binary to vextil-app
cp target/release/sparrow.exe ~/vextil-app/packages/bridge/sparrow/sparrow.exe

# 6. Push updated branches
git push origin main --force-with-lease
git push origin upstream-tracking
```

## Key Files Modified by Vextil

- `src/main.rs` — CLI dispatch, border offset, multi-bin output
- `src/util/io.rs` — CLI args (-m, -d, --max-strip-width), output types
- `src/config.rs` — MultiBinConfig, target_density
- `src/optimizer/mod.rs` — optimize() signature, optimize_multi_bin()
- `src/optimizer/separator.rs` — container_border_offset param
- `src/optimizer/explore.rs` — target density check
- `src/quantify/mod.rs` — expand_rect()
- `src/quantify/tracker.rs` — container_border_offset in CollisionTracker
- `src/util/listener.rs` — MultiBinSolutionListener trait
- `src/util/svg_exporter.rs` — MultiBinSvgExporter

## Files Created by Vextil (Not in Upstream)

- `src/optimizer/bin_manager.rs`
- `src/optimizer/lbf_multibin.rs`
- `UPSTREAM_SYNC.md` (this file)

## Upstream Version

Last synced with upstream at commit `881cdcb` (jagua-rs 0.7.0 from crates.io) on 2026-03-22.
