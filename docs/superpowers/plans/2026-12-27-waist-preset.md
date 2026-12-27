# Multi-level joints and layout presets Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a waist to the five anatomical seams, keep six usable joint pairs on seven parts, and analyze the actual export layout before saving it.

**Architecture:** The cutter transfers intact mates as their owner splits. A tree of part IDs drives collision checks, assembly order and exploded previews. The native layer analyzes the current export in memory with the same geometry routine used on 3MF load, retaining an independent original-model analysis.

**Tech Stack:** Rust 2021, glam, Tauri 2, React, TypeScript, Three.js, Node tests, Vite.

**Spec:** [Original studio spec](../specs/2026-12-26-invora-surface-design.md), amended by this approved delta: socket owners may move intact, including to detached solids. Reject damage, not changes in parentage. Original single-source, closed-rim, wall, fit and full-resolution requirements remain. Show the conflicting seam, actual pair and insertion order. In VI/EN distinguish settings actually generated from checks left to the operator. Show source vs split basis for volume, settings and cost; never imply actual fan, measured strength, adhesion or sliced time from a geometry heuristic.

## Global Constraints

- Work on `fix/waist-and-preset` from `323a2297`; no staging, commit, push, release or changes to unrelated tests. Use local authorized data only.
- Keep legacy plane, patch, color, normal 3MF and five-seam behavior. Defaults: 0.20 mm radial per side, 0.25 mm axial clearance, 1.60 mm wall, 260 × 260 × 255 mm bed.
- Display-only operations never edit geometry. Old results or costs must not be published after a newer request, edit, cancel, reload, material or layout change.

## Review Focus

- The waist may be cut first or last. Track the correct mesh, not only part 0 or the most recently cut part (1).
- A valid rim can still trim a peg tip, a socket floor, a wall or a prior cap (1).
- A plug may be on the parent. Reverse its relative motion, not the physical key (2).
- Combined bed contact can hide a floating or point-supported piece. Recheck orientation in the slicer (3).
- The arranged geometry, the displayed assembly, and the original file may have different heights, fan advice, support, brim and costs (3–5).

---

## Execution ledger

- [x] **bridge** confirmed clean branch at the approved base. Existing red cases: adding a belt near Z133.5 mm after five seams in v0.6.0 fails the torso-only guard. The 249 mm, 962,120-face source also gives six lines including two density notices and a guessed fan value.
- [ ] Each owner records a failing targeted run before changing behavior, then runs the same checks green. **seams** coordinates engine builds, **bridge** runs native builds, **studio-demo** UI build, **verifier** full suites and independent probes. No duplicate full builds.

### Task 1 — cut any current solid, preserve both mates (seams, seat)

**Files:** `src/{surface,splitter,lib,seam_seat}.rs`, `tests/surface_seams.rs`. **Interface:** `MultiSplitResult.joint_pairs: Vec<JointPair>` in enabled report order, `JointPair {socket_part: usize, peg_part: usize}`. A replaces the selected owner, B appends. Preserve old report type; empty pairs for legacy.

- [x] Reproduce the original error using `INVORA_VEGETA_3MF`, `cargo test --test surface_seams -- --include-ignored --nocapture`. Assert 7 closed parts, 6 distinct pairs, moved sockets, reverse ordering and previous 5-seam output. Reject a cut through actual connector geometry.
- [x] Track oriented cap, peg and bore triangles in `JointGuard::capture`, determine each transferred side via `detaches`, then `recheck` on the actual final owners. Reject split faces, inadequate floor and thin walls. Use stable IDs in `seam:<ids>:<code>:<details>`; do not disable protection to make the belt work.
- [x] Owner isolated sweep/seat tests: 17/17 including five-rim replay. Reviewer checked 6/6 valid transfer chains and four rejects; review precise affected IDs on interacting later cuts.
- [x] Repeat the fixture tests and `cargo test --lib seam_seat`. Hand off assembled and arranged exports, axes, pair ownership and sequence to verification.

### Task 2 — collision-free order (fit-review)

**File:** `src/seam_sweep.rs`. **Interface:** `check_assembly(parts: &[&Mesh], joints: &[(usize, usize, Vec3)]) -> Result<Vec<usize>, String>` with socket → peg axis.

- [x] In `cargo test --lib seam_sweep` cover nonzero parent, reversed peg, blocked ancestor, disconnected graph, cycle and valid shared contact.
- [x] Traverse from part 0, derive directed insertion constraints against all other solids and enforce parent-first order. Re-run unit tests and independent 7-part sweep checks. Return actual part IDs excluding root; derive cumulative explode offsets from the same tree.

### Task 3 — analyze parts and explain presets (references)

**Files:** `src/analyzer.rs`, `src/preset.rs`, `tests/waist_preset.rs`. **Interfaces:** `analyzer::analyze_parts(parts: &[PartMesh], material: &str, nozzle: f64, hint: Option<Archetype>) -> Result<AnalysisReport, String>`; `GeneratedPresetBundle.notices: Vec<PresetNotice>` with string `code`, `kind` (`auto` or `action`), `vi`, `en`. Preserve `warnings` for old consumers. Keep validator errors separate.

- [x] Initial red: `cargo test --test waist_preset` failed both tests (guessed fan default; missing structured guidance).
- [x] Repeated `layout_reanalysis_matches_the_same_3mf_after_reopen` with `INVORA_LAYOUT_3MF` targeting all four real waist-first/last × assembled/plate variants. All passed. On the waist-last plate, Z = 116.244 mm, 981,800 triangles, estimated contact 36.9 mm² across seven objects, outer brim 8 mm. The 249 mm source travel rule does not apply to this plate.
- [x] Expand tests and assert one density notice, no invented fan reading, literal emitted settings after overrides, no PLA advice when support is off. Compare direct and reopened geometry, including invalid input and point contact.
- [x] Feed current part coordinates and connectivity into the same instance analyzer as 3MF. Group changes by topic using actual output keys. Flag low contact and settings requiring human verification. Avoid stale material advice. `cargo test --test waist_preset --test preset_golden` passed 5 + 7 cases, with the direct/reopened comparison also passing against the actual prior 6-part plate. Estimation shares the 3MF per-body stride; near-bed area counts downward triangles with centroids in the lowest 0.30 mm. It is not a measured footprint or an adhesion guarantee.

### Task 4 — native state, DTOs and export (bridge)

**Files:** `src-tauri/src/*.rs`, `ui/src/lib/{types,api}.ts`. **Interface:** `analyzeSplit(resultId, req, power, smooth): Promise<SplitAnalysisDto>`; `result_id`, `arranged`, `smooth`, `analysis`, `mesh_summary`, `bundle`, `cost`, `joint_count`, `min_wall_mm`, `min_engagement_mm`, `min_peg_diameter_mm` (nominal base only). Preset, install, export and cost operations take an optional result ID. Expose actual `socket_part` and `peg_part` on DTO reports and localized split errors with `cutIds`.

- [ ] `cargo test --manifest-path src-tauri/Cargo.toml --lib` must exercise stale IDs, source restoration, invalid jobs, pair mapping and direct vs reopened 3MF. Include local fixture explicitly, never count a skipped fixture as a pass.
- [x] Use the final export coordinates, never display offsets or stale source slicer metadata. Tie settings, strength guidance and cost to the chosen result. Re-run the native tests and pass measurements to the verifier.

### Task 5 — visible errors, correct pair and active basis (studio-demo, inspector, solidcraft)

**Files:** `ui/src/App.tsx`, `ui/src/tabs/{PresetTab,CostTab,SplitTab,split*}.tsx`, `ui/src/components/Viewport3D.tsx`, `ui/src/lib/{i18n,splitSession,splitCopy,studioGeometry,studioCamera}.ts` and focused `ui/tests/*.test.ts`.

- [x] Test swapped ownership, hidden pair, cumulative translations, localized errors naming only conflicting guides, analysis action, stale analysis, grouping and material changes. Verifier reported `node --test ui/tests/*.test.ts` passed 64/64 after the display adjustments.
- [x] Inspector SSR 14/14: paired owners, distinct peg length and socket depth, 7-part review, conflict label and direct analysis action. Viewport tests 18/18: report-index pair focus, inherited offsets and failed-draft highlighting.
- [x] Use `jointFocusReq: {reportIndex, seq}` and `splitError: {message, cutIds}`. Keep failed drafts editable and mark the actual affected seams red. Expose analysis of current result vs source, identify assembled display vs arranged data. Keep validation, automatic choices and user checks separate.
- [ ] Run `npm --prefix ui run build` and inspect the actual desktop.

### Task 6 — independent evidence (verifier)

- [x] Initial independent seven-part waist-last checks: seven closed oriented solids, all 481,060 original vertices retained, 6/6 overlong controls rejected, 36 directed insertion checks, order `[4, 5, 6, 1, 2, 3]`. Waist-first engine order `[1, 2, 3, 4, 5, 6]`.
- [x] Both orders: verifier checked seven connected solids, six paired joints, 72 directed sampled sweeps, 12 blocked controls. Plates at Z0, no XY overlap, 200.643 × 147.403 × 116.244 mm, rigid alignment residual ≤0.000051 mm. Full volume 306.043 cm³ vs sampled 305.913 cm³. Estimated near-bed area 36.88 mm², including 0.68 mm² head and 0.70 mm² upper torso; inspect orientation, supports and first layer before printing.
- [x] Desktop bridge comparison, Ender-PLA quantity one, 150 W, tier 3, VAT 8%: direct and reopened export match process JSON (same name), all seven contact estimates, height, volume and estimated costs. Minor surface area rounding (≤0.03 mm²) from coordinate serialization did not affect settings. Original 34,829.41 VND vs layout 35,890.16 VND (191.83 g, 9.04 h), estimated only. In-session layout adds a joint check from six surviving connector reports not recoverable from generic 3MF. Report counts: original 4 auto + 1 action, layout 3 auto + 3 actions.
- [ ] Run serialized root `cargo test`, native and UI checks by designated owners. Check draft → error → fix → analyze result → change setting → export, plus original model restoration. Record limits; no physical print claims.
