# Figure Finish and Square Fit Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver a testable Windows build and a small fit gauge for the approved figure finish and joint changes.

**Architecture:** Use `feature/quality-plate` at `963c733`, not the older website checkout. Resolve the process once in Rust for whole models and plate exports. Share the square profile and gap calculation between plane and surface cuts, with explicit manual settings preserved through Tauri and React.

**Tech Stack:** Rust, glam, Tauri, React/TypeScript, 3MF, Creality Print 7.3.

**Spec:** [Thiết kế đã chọn](../specs/2026-12-29-figure-fit-design.md)

## Global Constraints

- No live installation, preset overwrite, publication, or unrelated website edits. No new dependencies. Keep installed Creality parent validation, custom overrides, existing joint kinds, geometric and plate safety checks.
- Units are mm per side; defaults: 0.25 end gap and 1.60 wall. Distinguish physical calibration from computed fit.

## Review Focus

- Figure segments reclassified after splitting must use the intended figure settings without affecting unrelated mechanical jobs.
- Explicit layer choice, other materials and disabled support must not be overwritten by Auto.
- Socket corners must fit even at the narrowest slice; tiny cuts must reject unsafe geometry.
- Changing joint or clearance must invalidate previous previews and exports.
- Interior relief must not pull apart the exposed rim or prevent full seating.

### Task 1: Figure preset and pose

**Files:** `src/preset.rs`, `src/print_layout.rs`, `src-tauri/src/layout.rs`, `tests/preset_golden.rs`, `tests/print_layout.rs`, `src-tauri/src/surface_tests.rs`.

- [ ] Add `figure_finish_auto_and_overrides` and plate regression coverage: assert `layer_height_mm == "0.08"`, stock Standard parent, 12 layers, 0.96 mm, 28 mm/s, 1.00 flow, Gyroid 15%, same-PLA interface 4/0.20/25 and positive Z. Test explicit layer, disabled support, PETG, non-figure and split figure. Add a competing stable pose case where the detailed side or mating rim should face away from support.
- [ ] Run `cargo test --test preset_golden` and `cargo test --test print_layout` to confirm failures on old defaults.
- [ ] Implement in `generate_with_stock_layer` before dependent speed, thickness, cost and name calculations. Retain material-aware separation and restrict automatic ironing to suitable flat tops. Carry original figure intent into per-plate generation while keeping actual plate metrics. Adjust existing detail and joint scores without relaxing bed-contact checks.
- [ ] Re-run both suites and Tauri library tests; commit only the task paths.

### Task 2: Square connector, seat and controls

**Files:** `src/splitter.rs`, `src/seam_seat.rs`, `src/smart_draw.rs`, `src/contour_cut.rs`, `src-tauri/src/lib.rs`, `ui/src/App.tsx`, `ui/src/lib/{types,splitCopy,i18n}.ts`, `ui/src/tabs/{SplitTab,splitReview}.tsx`, `tests/surface_seams.rs`, `ui/tests/splitSession.test.ts` and affected exhaustive matches.

- [ ] Add tests for `square_gap(width_mm: f64) -> f64`: `assert_eq!(square_gap(6.), 0.12); assert_eq!(square_gap(12.), 0.15);` and check midpoint 0.135 within floating tolerance. Test manual 0.20, oblique cuts, thin walls, multiple joints, watertightness, matching perimeters and nonzero internal relief. Cover UI invalidation on fit edits.
- [ ] Run `cargo test --lib square` and `cargo test --test surface_seams`; record missing square behavior before implementation.
- [ ] Add `JointKind::SquarePeg`, transport as `square`; use explicit automatic versus manual selection. Compute gap from final flat-to-flat width, interpolate linearly and clamp to 0.12–0.15. Use one eight-edge outline with small corner flats and normal-offset socket; include greatest corner reach in sizing and wall checks. Preserve the lead-in and 0.25 end gap. Keep the exterior rim identical, recess only the inner seating zone by at most 0.08 where validated, and account for void volume. Retain collision, sweep and manifold checks.
- [ ] Use existing groove alignment for suggested/drawn seams, regression-test against flat alternatives. Default new app cuts to auto square, expose manual per-side setting and actual fit in both languages, preserve explicit old selections. Invalidate cached geometry and layouts on change.
- [ ] Run Rust and frontend split tests and build TypeScript. Commit the scoped changes after verifying exported geometry, not just reports.

### Task 3: Printable gauge and Windows package

**Files:** `examples/figure_fit_gauge.rs`, `tests/vegeta_joint_split_e2e.rs`, `docs/SPLITTING.md`.

- [ ] First assert a round trip through `write_3mf` and `load_parts` has distinct closed, non-overlapping parts on the bed with 0.12, 0.15 and 0.20 gaps per side. Check the old implementation cannot supply these cases.
- [ ] Generate a small gauge using production geometry and identify the three sizes unambiguously. Document 100% scale, use the same filament and test without force. Run `cargo run --example figure_fit_gauge` and independently check the resulting archive.
- [ ] Run `cargo test`, `cargo test --manifest-path src-tauri/Cargo.toml --lib`, `node --experimental-strip-types --test ui/tests/*.test.ts`, and `npm --prefix ui run build`. Run the real Vegeta case if its input exists; report skipped cases. Check `git diff --check` and commit scoped files.
- [ ] Build `cargo build --release --manifest-path src-tauri/Cargo.toml`, verify the Windows binary and ZIP contents, provide a local download and explicitly note that physical fit and finish require a test print.
