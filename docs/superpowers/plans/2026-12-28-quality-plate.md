# Smart Print Layout Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Quality-first, verified per-part placement, exact plate preview, multi-file 3MF and optional one-click per-plate Creality preset.

**Architecture:** Rust computes immutable rigid poses for assembled surface parts. Tauri keeps one export snapshot and per-plate indices, applies those poses to full meshes, and targets all analysis and writes by plate and result. React maps the same poses onto the source preview and retains custom requests by member ID when repacking.

**Tech Stack:** Rust/glam, Tauri, TypeScript/React/Three.js; existing preset analyzer and file writers.

**Spec:** docs/superpowers/specs/2026-12-28-quality-plate-design.md

## Global Constraints

- Windows, v0.8.2, 260 × 260 × 255 mm, gap >= 8 mm, no rescaling, seam edits or guessed ownership. Keep legacy, color and unarranged paths. No real installation or publication.
- Plate numbers are zero-based internally and one-based in UI. Placement.quat is [x,y,z,w] applied to absolute CAD coordinates, then translation in mm. Every source index used exactly once. Preserve the original assembly preview and result ID contract.
- Use the nested feature/quality-plate checkout only. Independent file ownership; no root checkout edits. Tests before implementation, scoped commits and final review.

## Review Focus

- Peg tips cannot be the sole bearing surface; irregular meshes require stable support.
- Two plates cannot overlap in exported coordinates within one file; names and source protection cover sibling paths.
- Switching plates must not install a stale preset or reuse the unsplit model.
- Brim growth / incompatible settings must preserve edits on split and prevent unsafe export.
- Hiding parts, orbiting or inspecting a pair cannot change export or displace the bed.

### Task 1: Orient parts and pack plates

**Files:** `src/print_layout.rs`, `src/lib.rs`, `tests/print_layout.rs`.

**Interfaces:** `invora_print_studio::print_layout::plan(result:&MultiSplitResult, bed:[f32;3], margins:&[f32], groups:&[usize]) -> Result<Vec<Vec<Placement>>,String>`. One positive reserved margin per part; empty defaults to 8 mm, groups default 0. No mixed groups. Placement derives Clone, Debug, Serialize and has public `part_index:usize, quat:[f32;4], translation:[f32;3], contact_mm2:f32, overhang_mm2:f32, score:f32, reason:String, caution:bool` (score 0..100, reason stable/flat/joint/support). `Placement::apply(&self,mesh:&mut Mesh)`.

- [ ] RED `cargo test --test print_layout`: assert stable bed contact, peg-only refusal, overheight, deterministic layout and group splits, `ids.sort(); assert_eq!(ids,(0..n).collect::<Vec<_>>())`.
- [ ] Implement bounded pose scoring (35/25/20/15/5) and exact final validation. Keep old API for comparison. Compare with prior poses on local Vegeta + both trophies. GREEN same test plus `--release -- --include-ignored --nocapture` with fixture paths available. Commit scoped files.

### Task 2: Bind profiles and writes to the same plate

**Files:** `src-tauri/src/{lib,geometry,layout,surface_tests,plates}.rs`.

**Interfaces:** `split_multi_cmd` adds optional `plateOptions:{margins:number[],groups:number[]}`; rerun same cuts to optimize again. Response `plates?:{placements:Placement[],margin_mm:number}[]` (empty on non-quality). `analyze_split_cmd` and preset calls extend target with `plate_index` (default 0); `SplitAnalysisDto.plate_index`. `export_split_cmd` adds `plateIndex`, `overwrite` with safe defaults. `split_destinations_cmd({resultId,outPath,plateIndex})` returns `{paths:string[],existing:string[]}` for preview/confirmation. Process install and JSON no overwrite unless confirmed. `PRESET_EXISTS:` error prefix for collisions. `PLATE_FIT:` errors name failed part. Include only the selected plate when sending STL or SolidCraft, all plates for 3MF. Preserve unaffected one-plate paths.

- [ ] RED `cargo test --manifest-path src-tauri/Cargo.toml --lib`: assert per-plate selection, stale IDs, exactly one object per assigned ID, no overwrite, denied source alias, reloaded geometry, no accidental source preset.
- [ ] Use 10 mm default margin, conservative support room, validate wider brim requests before install and replan through options. Add verified files via staging, safe naming and explicit partial errors. GREEN rerun Tauri tests with temp directories, fixtures and install sandbox. Commit backend.

### Task 3: Plate controls, preview and profiles

**Files:** `ui/src/App.tsx`, `ui/src/components/Viewport3D.tsx`, `ui/src/tabs/{SplitTab,splitReview}.tsx`, `ui/src/lib/{types,api,useLayoutProfile,splitCopy,plateLayout}.ts`, related CSS and `ui/tests/*.test.ts`.

**Interfaces:** Task 1 placements, Task 2 commands. Only offer plate controls for nonempty plates. Shared settings on initial split; edits retained per group by original part ID. Invalidate on changed cuts. Repack with same cuts, updated margins and groups. Never use stale or source profile, automatic preset writes, or unsupported per-plate assumptions. Show costs for selected plate explicitly; no misleading totals.

- [ ] RED `node --experimental-strip-types --test ui/tests/*.test.ts`: assert plate transforms, count, UI states, navigation, stale guard, reflow inheritance, overwrite prompts, VI/EN controls.
- [ ] Implement interactions per spec, correct plate origin, hidden and isolated state reset for bed, presets on demand, JSON fallback, explicit multi-file confirmation, no-block export on preset failure. GREEN same suite and `npm --prefix ui run build`. Commit UI.

### Task 4: Integration

- [ ] Verify all local fixtures; compare old/new contact, overhang, stability, joint exposure and reopen exported files. Review changed code and resolve findings. Run Rust tests and Clippy, Tauri tests including local round trips, UI tests/build, and `cargo build --manifest-path src-tauri/Cargo.toml --release --features tauri/custom-protocol`. Expect passing tests, correct embedded bundle, no writes to real presets, no public release.
