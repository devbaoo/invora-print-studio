# <picture><source media="(prefers-color-scheme: dark)" srcset="site/assets/brand/invora-white.svg"><img src="site/assets/brand/invora.svg" width="42" alt=""></picture> Invora Print Studio

[Tiếng Việt](README.md) · **English** · [Product tour](https://devbaoo.github.io/invora-print-studio/?lang=en) · [Releases](https://github.com/devbaoo/invora-print-studio/releases)

Draw seams on a 3D model, inspect each peg and socket, then recalculate print settings and cost for the parts as they will sit on the plate. Invora prepares models for the **Creality SPARKX i7** and generates **Creality Print 7.3** presets. You still use a slicer to check the toolpaths and print.

**[Download for Windows x64](https://github.com/devbaoo/invora-print-studio/releases/latest/download/invora-print-studio.exe)** · [Latest release notes](https://github.com/devbaoo/invora-print-studio/releases/latest)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/assets/studio/edit-dark.webp">
  <img src="site/assets/studio/edit-light.webp" alt="Invora showing five proposed seams at the base of Vegeta’s neck, both shoulders and both hips.">
</picture>

## Get started on Windows

1. Save `invora-print-studio.exe` in a folder you can write to and open it. Install the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) first if it is missing.
2. Drop a **3MF, STL or OBJ** file into the window. Start with 3MF to generate a preset directly from the original. For STL or OBJ, split the model first and analyze the resulting parts.
3. Open **Analyze** to check dimensions and open edges. The reference setup uses a **0.4 mm** nozzle and a **260 × 260 × 255 mm** build volume. If you do not need to split a 3MF, go straight to **Preset**.

The app offers Vietnamese and English, with light and dark themes. Model processing happens locally. Invora uses the network to check for releases at startup and to download updates on request.

## From one figure to seven parts

**Choose the seams.** For an upright figure made of one connected solid, open **Split 3D → Auto suggest**. On this 249 mm Vegeta figure, Invora suggested the five seams shown above. Drag individual points to adjust them.

1. Select **Draw seam**. Drag across the front of the belt, then select **Add cut** to let Invora find the rest of the loop.
2. For manual control, place 4 to 128 points around the waist instead of dragging a stroke. Right-drag to rotate the figure and place points on the back. Click the first point again to close the loop, then select **Add cut**.
3. Check which seams are enabled. The eye icon only hides a seam. Clear **Include this cut** to leave it out of the next split.

**Preview the parts.** Turn on **Arrange on plate for export** to calculate settings for a plate layout. Select **Preview 7 parts**, then switch between **Assembled** and **Exploded**. Here the waist seam separates the upper and lower torso. The sockets for the neck and shoulders stay with the upper torso.

<p align="center">
  <img src="site/assets/studio/seven.webp" width="320" alt="Seven separated parts: head with neck, upper torso, lower torso, two arms and two legs.">
</p>

*Render of the exported geometry, not a photograph of a print. The Vegeta model is not included with the app.*

**Inspect all six joints.** Select a pair under **Connector → Inspect peg and socket**. Surface seams support keyed pegs that resist rotation and tapered pegs. In this example, the keyed waist peg is **6.95 mm** long, the socket is **7.20 mm** deep and the clearance is **0.20 mm per side**. The calculated assembly order puts the upper torso before the head and arms.

![Both sides of the neck connector in the six-part preview before adding the waist seam.](site/assets/studio/joint.webp)

*App screenshot: inspecting the neck on the six-part version, before the waist cut.*

If a cut damages an existing joint, leaves too little wall material or blocks insertion, adjust the marked seam and preview again. Geometric checks cannot establish printed fit or strength. Test-print a joint before committing to a large job.

## Choose a preset and estimate cost

Select **Analyze parts** in the preview. No export or reload is needed. In **Preset** or **Cost**, switch between **Original** and **Split result** to compare them. The 3D view shows the assembly even when calculations use the export layout.

- **Preset:** choose the filament and layer height. **Applied automatically** lists settings Invora changed. **Check before printing** covers decisions such as layer direction around a peg or cooling fan settings. Cooling advice is not a live fan reading.
- **Cost:** enter filament price, batch size, printer power and the electricity rate to estimate filament and electricity costs in VND. The split estimate uses the new geometry, not the original model’s slicing time.
- **Export and print:** export the parts as 3MF or STL. **Export .json** saves the Process preset only. With Creality Print 7.3 installed, enable **Include Easy-Peel filament preset** and select **Install to Creality Print** to add the companion filament preset. Restart Creality Print, select the presets and inspect orientation, bed contact, brim and supports after slicing.

<details>
<summary>View the plate, preset and cost after reopening the seven-part 3MF</summary>

![Seven parts arranged on the plate after opening the exported file.](site/assets/studio/plate.webp)

![Preset guidance separates applied settings from items that need checking.](site/assets/studio/preset.webp)

![Estimated filament and electricity cost for the seven-part layout.](site/assets/studio/cost.webp)

These screenshots use the reopened export. To keep the joint measurements available in **Preset**, analyze the parts directly from the preview while Invora still has the joint data.

</details>

## Updates

If you use v0.6 or v0.7.0, [download the new executable](https://github.com/devbaoo/invora-print-studio/releases/latest) into a separate folder and keep the old copy until you confirm the new version. From v0.7.1, open **Setup → Check for updates**. Invora checks the download size and SHA-256 digest. Save your work before choosing **Restart to update**.

## Developer reference

The release download is the **Tauri 2 + React + Three.js** desktop app. **`invora-studio.exe` is a separate Rust program** in this repository with a CLI and the older egui interface. The CLI commands below are not switches for `invora-print-studio.exe`.

### Build on Windows

Install stable Rust and Visual Studio Build Tools with C++ and the Windows SDK. For the Tauri app and frontend tests, also install WebView2 and Node.js 24 with npm. Run PowerShell from the repository root:

```powershell
# CLI: target\release\invora-studio.exe
cargo build --release --locked --bin invora-studio

# Desktop: src-tauri\target\release\invora-print-studio.exe
npm --prefix ui ci
npm --prefix ui run build
cargo build --release --locked --manifest-path src-tauri/Cargo.toml
```

### CLI

Replace `model.3mf` with your file and use fresh output names. `analyze` reports bounds, volume, part and triangle counts, and watertightness. Use `preset` or `--cli` for detailed analysis and preset generation from 3MF.

```powershell
$cli = '.\target\release\invora-studio.exe'
& $cli analyze model.3mf --json
& $cli preset model.3mf --material ender-pla --lh 0.12 --out process.json --json
& $cli --validate process.json --json
& $cli split model.3mf --mode z --z 60 --joint keyed --out parts.3mf
& $cli cost model.3mf --material pla-plus --batch 2 --tariff tier3 --vat 8 --json
& $cli --help
```

| Task | Options and limits |
| --- | --- |
| Preset | 13 materials, 8 geometry categories. `--lh`: `auto`, `0.08`, `0.12`, `0.16`, `0.20`, `0.24`, `0.28` mm. Overrides include `--archetype`, `--orientation`, `--support`, `--interface`, `--interface-slot` and `--light-colors`. |
| Save or install | `--name` sets the name, `--export-next` saves beside the 3MF, `--out` sets a path. `--install` installs the Process preset, `--install-filament` installs the filament preset. `--overwrite` permits replacing existing presets. |
| Split | `split` makes planar cuts on 3MF/STL/OBJ. `--mode auto` can leave a part unchanged if it cannot split cleanly. `--z` is in mm from the bottom. `--joint`: `keyed`, `tapered`, `dovetail`. Use `--clearance`, `--arrange-plate` or `--keep-assembled`. Use the Tauri app for multiple editable surface seams. |
| Cost | `--price-per-kg` (VND/kg), `--watts` (default 150 W), `--tariff` (`tier1` to `tier5`, default `tier3`, or `commercial`), `--rate` (custom VND/kWh), `--vat` (default 8%). |

For 3MF, `cost` tries OrcaSlicer, Bambu Studio or PrusaSlicer, then embedded slicing data, then an estimate. For STL/OBJ the CLI uses only a mesh estimate. Set the slicer path with `--slicer` or `INVORA_SLICER`, and the SolidCraft path with `INVORA_SOLIDCRAFT`. Prices and calibration factors live in `%APPDATA%\Invora\` (`prices.json`, `calibration.json`).

### Tests

```powershell
cargo test --release --locked
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib
node --test ui/tests/*.test.ts
```

[Preset rules](docs/PRESET_RULES.md) · [Splitting](docs/SPLITTING.md) · [SolidCraft](docs/SOLIDCRAFT.md) · [Costing](docs/SLICER_COST.md) · [MIT license](LICENSE) © 2026 devbaoo
