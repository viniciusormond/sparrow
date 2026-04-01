# Story 1.1: Fix DSRP Panic on Empty Large Items Filter

Status: Done

## Story

As a Vextil nesting user,
I want the Sparrow optimizer to handle edge cases gracefully during disruption,
so that nesting execution does not crash with exit code 101 when the large-item filter yields no results.

## Background & Context

The `disrupt_solution` function in `src/optimizer/explore.rs` implements Algorithm 12's disruption strategy. It selects two "large" placed items (by convex hull area) and swaps their transformations to escape local optima.

**The bug:** The function guards against `placed_items.len() < 2` (line 99), but then filters placed items by a `ch_area_cutoff` derived from `instance.items` (input items). When no placed items pass this filter, the `.expect()` on line 152 panics:

```
thread 'main' panicked at src/optimizer/explore.rs:152:63:
[DSRP] failed to choose first item
```

**Root cause:** The cutoff is computed from the full instance item set, but applied to placed items in the current layout. These sets can diverge — e.g., when the optimizer has only managed to place small items so far, none of which meet the "large" cutoff.

**Impact:** Sparrow crashes with exit code 101. The Bridge reports `success=False` with 0 placements, and the user sees a nesting failure in the Vextil frontend.

## Acceptance Criteria

1. `disrupt_solution` never panics when `large_items` filter returns an empty iterator
2. When no items pass the large-item filter, the function falls back to selecting from all `placed_items` (consistent with the existing fallback pattern for the second item on lines 163-167)
3. Existing integration tests (`swim`, `shirts`, `trousers`) continue to pass
4. No behavioral change for the normal case where large items exist

## Tasks / Subtasks

- [ ] Task 1: Fix the first item selection panic (AC: #1, #2)
  - [ ] Replace `.expect()` on line 152 with `.or_else()` fallback to all `placed_items`
  - [ ] Add `warn!` log when falling back
- [ ] Task 2: Verify existing tests pass (AC: #3)
  - [ ] Run `cargo test` and confirm all 3 integration tests pass
- [ ] Task 3: Verify compilation (AC: #4)
  - [ ] Run `cargo build --release` successfully

## Dev Notes

### Technical Approach

The fix follows the **existing pattern** already used for the second item selection (lines 156-167), where `.or_else()` falls back to any placed item when the filtered set is empty. Apply the same pattern to the first item:

```rust
// BEFORE (panics):
let (pk1, pi1) = large_items.clone().choose(&mut sep.rng)
    .expect("[DSRP] failed to choose first item");

// AFTER (graceful fallback):
let (pk1, pi1) = large_items.clone().choose(&mut sep.rng)
    .or_else(|| {
        warn!("[DSRP] no items passed large-item filter, falling back to all placed items");
        sep.prob.layout.placed_items.iter().choose(&mut sep.rng)
    })
    .expect("[DSRP] failed to choose first item (no placed items at all)");
```

The outer `.expect()` is safe because we already guard `placed_items.len() < 2` at line 99.

### Key Files
- `src/optimizer/explore.rs` — the only file to modify

### Testing Strategy
- Run existing integration tests: `cargo test`
- The panic scenario is hard to reproduce deterministically (depends on RNG and specific item configurations), so the fix is validated by code inspection + existing test suite

## References
- Algorithm 12: https://doi.org/10.48550/arXiv.2509.13329
- Vextil Bridge error log triggering this: `[DSRP] failed to choose first item` at exit code 101

## Dev Agent Record

### Agent Model Used
Claude Opus 4.6 (1M context)

### Completion Notes List
- Fixed `.expect()` panic on line 152 by adding `.or_else()` fallback to all placed items
- Pattern is consistent with existing fallback for second item selection (lines 163-167)
- `cargo build --release` succeeds
- All 3 integration tests pass (swim, shirts, trousers)

### File List
- `src/optimizer/explore.rs` — added `.or_else()` fallback with `warn!` log on first item selection
