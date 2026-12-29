# Changelog

## 0.10.0 - Adaptive presets and print quotes

- Choose Auto, Quality, Balanced or Fast. Plain models can use thicker layers without applying speed shortcuts to joint walls. Detailed PLA figures keep the tuned automatic finish. STL and OBJ imports use their own geometry and names.
- Recalculate estimates for the current profile and plate. Enter the total filament directly from your slicer (including support and purge) and the print time, or edit individual amounts. Clearing a value restores the estimate.
- Include printer wear, labor, failed attempts and packaging. Compare rounded selling prices, fees and expected profit against a market price you enter. Adjust the defaults to match your shop; estimates are not a substitute for slicing.
- Windows: choose the per-user setup program for a new installation or the portable executable to run without installing.

## 0.9.1 - Local waist cuts and upright heads

- Combine a local plane picked on the model with surface seams in one preview and export. Keep the selected section flat and protect earlier joints. Full planes and painted patches remain separate.
- Arrange detected heads neck-down with the crown up. Check contact and the supported collar before accepting a pose; never silently turn a detected head face-down to save support.
- Recommend supports and a brim on the affected plate, and warn when the head cannot be supported safely. Check the sliced support preview before printing.

## 0.9.0 - Figure Fit and Smart Print Layout

- Arrange split surface parts on one or more print plates and inspect the actual export poses. Generate and install matching Creality Process presets per plate.
- Improve Auto PLA figure profiles on the SPARKX i7 with a 0.4 mm nozzle: 0.08 mm layers, denser top surfaces and a tuned support interface.
- Default new desktop cuts to chamfered square pegs with 0.12–0.15 mm of automatic side clearance. Retain manual fit and legacy joint choices.
- Preserve mating rims, protect previous joints during later cuts, and reject open square-joint meshes.
- Add a printable gauge for 0.12, 0.15 and 0.20 mm per-side fit. Confirm fit on your printer before printing the full figure.

## 0.3.0

Rebrand to **Invora Print Studio** (crate `invora-print-studio`, binary `invora-studio`).

### R1 – Presets
- Golden-fixture tests (`tests/preset_golden.rs`, `tests/fixtures/*.3mf`).
- Tall-bedslinger anti-snap (>=120 / >=160 mm), underside-HD overhangs, safe ironing and scarf gates. See `docs/PRESET_RULES.md`.
- Materials extended to 13 (PLA+, Hyper PLA, PETG variants, PETG-CF, ABS, ASA).

### R2 – Split
- `split` command and Split tab: `TaperedPeg`, `KeyedPeg`, `Dovetail` joints; 0.20 mm radial / 0.25 mm axial clearance, 1.60 mm min wall.
- Verification report: watertight A/B, volume error, min wall, cap gap, interlock, measured clearances.
- 3D preview: explode, wireframe, joint markers, build-plate grid.
- Split tab: verification pills now wrap inside the left column instead of clipping.
- SolidCraft export + Explorer reveal; verified with MCP `open` + `measure` on a `Goku+bust.3mf` split (3 watertight bodies, 0 errors). See `docs/SOLIDCRAFT.md`.

### R3 – Cost
- `cost` command and Cost tab: VND filament catalog, EVN 5-tier tariff (Decision 2892/QD-BCT, effective 2026-11-01), VAT, printer watts.
- Orca/Bambu/Prusa CLI slicing when installed; 3MF slice metadata fallback; EMA-calibrated estimate otherwise.

### R4 – UI
- VI/EN i18n, theme, animation and widget modules.

### R5 – Workflow & quality gate
- `/opus` architecture sign-off, `/sonnet` + `/ponytail` small-task execution via `claude-auto-switcher`, Gate 1 and Gate 2 verification.
- Docs polish: deep source links, UI audit verdicts for all 7 screenshots.

## 0.2.0
- Tall bedslinger anti-snap supports and Underside-HD overhangs.

## 0.1.0
- Initial release: 3MF analyzer and Creality Print 7.3 preset generator.
