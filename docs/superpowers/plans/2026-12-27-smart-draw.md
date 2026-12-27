# Smart Draw Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Complete a noisy front stroke into an editable, validated waist seam alongside five automatic seams.

**Architecture:** Reuse mesh section extraction and surface seam validation. Send the completed knots (not raw brush samples) back through the desktop bridge; never mix legacy cuts into the seam engine.

**Tech Stack:** Rust, glam, Tauri, TypeScript, React, Three.js; no new dependencies.

**Spec:** [Approved design](../specs/2026-12-27-smart-draw-design.md)

## Global Constraints

Keep explicit closed knots editable, preserve plane/patch workflows, preview before splitting, and retain assembly and export guards. Local work only; do not publish. Keep unrelated showcase changes separate.

## Review Focus

- Dense, uneven samples and backtracking must not bias the loop.
- A nearby arm must not be included in a torso cut.
- Ambiguous, disconnected or tiny traces must retain their draft.
- Submitted coordinates, orientation and closed state must match preview.
- Stale requests or undo must not replace earlier seams.

### Task 1: Surface completion

**Files:** `src/surface.rs`, `src/lib.rs`, `tests/surface_seams.rs`.

- [ ] Add failing `smart_draw` tests for a noisy half-section, reversed and near-closed strokes, >128 samples, a nearby groove, tiny strokes and competing rings. Verify failure with `cargo test --test surface_seams smart_draw`.
- [ ] Add `surface_seam_from_stroke(parts: &[PartMesh], points: &[Vec3], view_dir: Vec3) -> Result<SurfaceSeam, String>`. Filter and resample by arc length. Infer direction from a robust plane fit or stroke tangent and view. Search a bounded neighborhood, preferring a nearby narrow section only when consistent with the samples. Reject ambiguous matches. Resample actual mesh crossings into 4–128 ordered knots and validate with existing seam checks. Retry nearby candidates before rejecting, without moving an accepted seam during export.
- [ ] Run synthetic tests, then `cargo test --release --test surface_seams smart_draw -- --ignored --nocapture` with `INVORA_VEGETA_3MF` set. Perturb only front belt samples and assert 5 original seams, 7 watertight parts, 6 valid pairs, intact hands and safe walls. Commit scoped engine changes.

### Task 2: Drawing and desktop integration

**Files:** `src-tauri/src/{lib.rs,surface_tests.rs}`, `ui/src/{App.tsx,components/Viewport3D.tsx,lib/api.ts,lib/splitSession.ts,lib/splitCopy.ts,lib/studioGeometry.ts,tabs/SplitTab.tsx}`, `ui/tests/{splitSession,studioGeometry}.test.ts`.

- [ ] Add failing routing, returned-knot, draft/undo, error highlighting and stale-result tests; verify with `node --experimental-strip-types --test ui/tests/*.test.ts` and `cargo test --manifest-path src-tauri/Cargo.toml --lib`.
- [ ] Pass an explicit completion intent through `strokeToCut` and `stroke_to_cut_cmd`. Keep deliberate closed paths exact. Support drag and open-point completion in Draw seam and route hand-drawn Ring/Auto with active surface seams to completion. Keep explicit patch and plane guards. Store returned closed knots without raw normals or false closure overrides. Highlight the failed span and retain the draft with actionable VI/EN guidance.
- [ ] Re-run both suites and `npm --prefix ui run build`. Verify old brush-only cuts and explicit knot editing still work. Commit scoped integration changes.

### Task 3: Star Trophy (user addition)

- [ ] Verify the source object count of both local Star Trophy exports. Test attached and unrelated shells, then a front stroke on each trophy. Keep every original vertex; reject accessories crossing the cut and unrelated objects. Do not present a failed split as an unchanged successful preview.
- [ ] Validate on the real files: two closed pieces, one verified joint and all original details retained. Keep the new regression in `tests/attached_details.rs`.

### Task 4: Desktop verification

- [ ] Run `cargo test`, the original ignored waist regression and the new real-model test. Check `git diff --check` and build with `cargo build --release --manifest-path src-tauri/Cargo.toml --features tauri/custom-protocol`.
- [ ] Exercise the local Windows build: suggest five seams, drag across front waist, confirm the back of the loop, preview seven pieces, undo and test an ambiguous stroke. Report any unverified steps and provide the local build without publishing.
