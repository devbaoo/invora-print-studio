//! VND cost breakdown: filament price catalog, EVN electricity tariff, and a learned
//! estimate-vs-actual calibration persisted under `%APPDATA%\Invora`.
use crate::preset::{CostEstimate, Material};
use crate::slicer::SlicerMetrics;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const EVN_TARIFF_EFFECTIVE: &str = "2026-11-01 (Decision 2892/QD-BCT)";
const EMA_ALPHA: f64 = 0.35;

pub struct FilamentSpec {
    pub material: Material,
    pub name: &'static str,
    pub min_vnd_per_kg: f64,
    pub default_vnd_per_kg: f64,
    pub max_vnd_per_kg: f64,
}

const fn spec(material: Material, name: &'static str, lo: f64, def: f64, hi: f64) -> FilamentSpec {
    FilamentSpec { material, name, min_vnd_per_kg: lo, default_vnd_per_kg: def, max_vnd_per_kg: hi }
}

static CATALOG: [FilamentSpec; 13] = [
    spec(Material::Petg, "PETG basic", 110_000.0, 120_000.0, 130_000.0),
    spec(Material::PetgSilk, "PETG silk", 110_000.0, 120_000.0, 130_000.0),
    spec(Material::PetgMatte, "PETG matte", 110_000.0, 120_000.0, 130_000.0),
    spec(Material::Pla, "PLA (budget)", 140_000.0, 145_000.0, 150_000.0),
    spec(Material::PlaPlus, "PLA+", 160_000.0, 165_000.0, 170_000.0),
    spec(Material::EnderPla, "Ender-PLA", 150_000.0, 165_000.0, 190_000.0),
    spec(Material::PlaMatte, "PLA Matte", 170_000.0, 195_000.0, 230_000.0),
    spec(Material::PlaSilk, "PLA Silk", 200_000.0, 235_000.0, 290_000.0),
    spec(Material::HyperPla, "Hyper PLA", 230_000.0, 280_000.0, 340_000.0),
    spec(Material::Tpu, "TPU 95A", 320_000.0, 380_000.0, 550_000.0),
    spec(Material::Abs, "ABS", 180_000.0, 210_000.0, 290_000.0),
    spec(Material::Asa, "ASA", 250_000.0, 310_000.0, 420_000.0),
    spec(Material::PetgCf, "PETG-CF", 300_000.0, 390_000.0, 450_000.0),
];

pub fn filament_catalog() -> &'static [FilamentSpec] {
    &CATALOG
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum EvnTariff {
    Tier1,
    Tier2,
    Tier3,
    Tier4,
    Tier5,
    Commercial,
    Custom(f64),
}

impl EvnTariff {
    /// VND per kWh, excluding VAT.
    pub fn vnd_per_kwh(self) -> f64 {
        match self {
            EvnTariff::Tier1 => 1901.0,
            EvnTariff::Tier2 => 2289.0,
            EvnTariff::Tier3 => 2894.0,
            EvnTariff::Tier4 => 3456.0,
            EvnTariff::Tier5 => 3844.0,
            EvnTariff::Commercial => 3117.0,
            EvnTariff::Custom(r) => r,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PowerSettings {
    pub printer_watts: f64,
    pub tariff: EvnTariff,
    pub vat_pct: f64,
}

impl Default for PowerSettings {
    fn default() -> Self {
        Self { printer_watts: 150.0, tariff: EvnTariff::Tier3, vat_pct: 8.0 }
    }
}

fn appdata_file(name: &str) -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Invora").join(name))
}

/// Temp file + rename so a crash mid-write never leaves a truncated store.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Missing or corrupt file -> defaults (a bad store must never block costing).
fn load_or_default<T: Default + for<'de> Deserialize<'de>>(path: &Path) -> T {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_json<T: Serialize>(v: &T, path: &Path) -> std::io::Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(v).map_err(std::io::Error::other)?)
}

/// User price overrides in VND/kg, keyed by `Material` variant name (e.g. "PlaPlus").
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PriceStore {
    pub prices: BTreeMap<String, f64>,
}

impl PriceStore {
    pub fn load_at(path: &Path) -> Self {
        load_or_default(path)
    }
    pub fn load() -> Self {
        appdata_file("prices.json").map_or_else(Self::default, |p| Self::load_at(&p))
    }
    pub fn save_at(&self, path: &Path) -> std::io::Result<()> {
        save_json(self, path)
    }
    pub fn save(&self) -> std::io::Result<()> {
        let p = appdata_file("prices.json").ok_or_else(|| std::io::Error::other("APPDATA not set"))?;
        self.save_at(&p)
    }
    pub fn set(&mut self, m: Material, vnd_per_kg: f64) {
        self.prices.insert(format!("{m:?}"), vnd_per_kg);
    }
    pub fn price_per_kg(&self, m: Material) -> f64 {
        self.prices
            .get(&format!("{m:?}"))
            .copied()
            .filter(|p| p.is_finite() && *p > 0.0)
            .unwrap_or_else(|| m.default_price_per_kg_vnd())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CalFactor {
    pub grams: f64,
    pub hours: f64,
}

impl Default for CalFactor {
    fn default() -> Self {
        Self { grams: 1.0, hours: 1.0 }
    }
}

/// Learned actual/estimate multipliers per material class + layer height.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CalibrationStore {
    pub factors: BTreeMap<String, CalFactor>,
}

fn cal_key(mat_class: &str, lh: f64) -> String {
    format!("{mat_class}@{lh:.2}")
}

fn ema(old: f64, est: f64, actual: f64) -> f64 {
    if est.is_finite() && actual.is_finite() && est > 0.0 && actual > 0.0 {
        ((1.0 - EMA_ALPHA) * old + EMA_ALPHA * actual / est).clamp(0.5, 2.0)
    } else {
        old
    }
}

impl CalibrationStore {
    pub fn load_at(path: &Path) -> Self {
        load_or_default(path)
    }
    pub fn load() -> Self {
        appdata_file("calibration.json").map_or_else(Self::default, |p| Self::load_at(&p))
    }
    pub fn save_at(&self, path: &Path) -> std::io::Result<()> {
        save_json(self, path)
    }
    pub fn save(&self) -> std::io::Result<()> {
        let p = appdata_file("calibration.json").ok_or_else(|| std::io::Error::other("APPDATA not set"))?;
        self.save_at(&p)
    }
    pub fn factor(&self, mat_class: &str, lh: f64) -> CalFactor {
        let f = self.factors.get(&cal_key(mat_class, lh)).copied().unwrap_or_default();
        let valid = |x| if (0.5..=2.0).contains(&x) { x } else { 1.0 };
        CalFactor { grams: valid(f.grams), hours: valid(f.hours) }
    }
    /// `est_*` must be the raw (uncalibrated) estimate, else the ratio compounds.
    pub fn record_actual(&mut self, mat_class: &str, lh: f64, est_g: f64, actual_g: f64, est_h: f64, actual_h: f64) {
        let f = self.factors.entry(cal_key(mat_class, lh)).or_default();
        f.grams = ema(f.grams, est_g, actual_g);
        f.hours = ema(f.hours, est_h, actual_h);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CostSource {
    Slicer,
    SlicerMetadata3mf,
    Calibrated,
    Estimate,
    /// The user typed at least one of grams / support / hours.
    Override,
}

/// Values the user measured or knows better than the estimator. `None` keeps the automatic number.
/// All weights and hours apply to the entire plate, not a single copy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CostOverrides {
    /// Includes support and purge. A valid total supersedes both component overrides.
    pub total_g: Option<f64>,
    pub model_g: Option<f64>,
    pub support_g: Option<f64>,
    pub hours: Option<f64>,
    pub price_per_kg: Option<f64>,
}

fn non_negative(v: Option<f64>) -> Option<f64> {
    v.filter(|x| x.is_finite() && *x >= 0.0)
}

fn positive(v: Option<f64>) -> Option<f64> {
    v.filter(|x| x.is_finite() && *x > 0.0)
}

/// Shop-side costs and pricing policy. Persisted in `%APPDATA%\Invora\cost_settings.json`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BusinessSettings {
    /// Printer wear per print hour.
    pub machine_vnd_per_hour: f64,
    pub labor_vnd_per_hour: f64,
    /// Hands-on minutes per plate (slicing, bed prep, removal, finishing).
    pub labor_minutes: f64,
    /// Probability that a print fails and its material, power and machine time must be spent again.
    pub failure_pct: f64,
    /// Packaging and accessories per unit.
    pub packaging_vnd: f64,
    /// Target margin as a share of the selling price.
    pub margin_pct: f64,
    /// Marketplace/payment fee as a share of the selling price.
    pub platform_fee_pct: f64,
    /// Price seen on the market for a comparable product, entered by the user.
    pub market_price_vnd: Option<f64>,
}

impl Default for BusinessSettings {
    fn default() -> Self {
        Self {
            machine_vnd_per_hour: 3_000.0,
            labor_vnd_per_hour: 30_000.0,
            labor_minutes: 10.0,
            failure_pct: 5.0,
            packaging_vnd: 3_000.0,
            margin_pct: 50.0,
            platform_fee_pct: 0.0,
            market_price_vnd: None,
        }
    }
}

impl BusinessSettings {
    /// No extra costs and no margin: the legacy "material + electricity" figure.
    pub fn zero() -> Self {
        Self {
            machine_vnd_per_hour: 0.0,
            labor_vnd_per_hour: 0.0,
            labor_minutes: 0.0,
            failure_pct: 0.0,
            packaging_vnd: 0.0,
            margin_pct: 0.0,
            platform_fee_pct: 0.0,
            market_price_vnd: None,
        }
    }

    /// Clamp NaN/negative/absurd values so a bad store or form entry cannot corrupt a quote.
    pub fn sanitized(self) -> Self {
        let nn = |v: f64, max: f64| if v.is_finite() { v.clamp(0.0, max) } else { 0.0 };
        Self {
            machine_vnd_per_hour: nn(self.machine_vnd_per_hour, 1e7),
            labor_vnd_per_hour: nn(self.labor_vnd_per_hour, 1e7),
            labor_minutes: nn(self.labor_minutes, 1e5),
            failure_pct: nn(self.failure_pct, 90.0),
            packaging_vnd: nn(self.packaging_vnd, 1e8),
            margin_pct: nn(self.margin_pct, 90.0),
            platform_fee_pct: nn(self.platform_fee_pct, 50.0),
            market_price_vnd: positive(self.market_price_vnd),
        }
    }

    pub fn load_at(path: &Path) -> Self {
        load_or_default::<Self>(path).sanitized()
    }
    pub fn load() -> Self {
        appdata_file("cost_settings.json").map_or_else(Self::default, |p| Self::load_at(&p))
    }
    pub fn save_at(&self, path: &Path) -> std::io::Result<()> {
        save_json(&self.sanitized(), path)
    }
    pub fn save(&self) -> std::io::Result<()> {
        let p = appdata_file("cost_settings.json").ok_or_else(|| std::io::Error::other("APPDATA not set"))?;
        self.save_at(&p)
    }
}

/// Suggested selling prices for one unit, from `CostBreakdown::per_unit_vnd` and the margin policy.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PricingBreakdown {
    pub cost_per_unit_vnd: f64,
    pub price_low_vnd: f64,
    pub price_suggested_vnd: f64,
    pub price_high_vnd: f64,
    /// The three margins are achieved after rounding the respective selling prices.
    pub margin_low_pct: f64,
    pub margin_pct: f64,
    pub margin_high_pct: f64,
    pub platform_fee_pct: f64,
    /// Net profit per unit at the suggested price, after the platform fee.
    pub profit_per_unit_vnd: f64,
    pub market_price_vnd: Option<f64>,
    /// Real margin if sold at the market price (negative = selling at a loss).
    pub market_margin_pct: Option<f64>,
    pub market_profit_vnd: Option<f64>,
    pub suggested_above_market: bool,
    pub market_below_cost: bool,
}

const PRICE_STEP_VND: f64 = 1_000.0;

/// Price that leaves `margin_pct` of the price as profit after a `fee_pct` platform fee,
/// rounded up to the next 1,000 VND. Zero means no positive price can be quoted.
pub fn price_for_margin(cost: f64, margin_pct: f64, fee_pct: f64) -> f64 {
    let deductions = margin_pct + fee_pct;
    if !cost.is_finite() || cost <= 0.0 || margin_pct < 0.0 || fee_pct < 0.0 || !(0.0..100.0).contains(&deductions) {
        return 0.0;
    }
    // Calculate deductions in VND per step so an exact step isn't rounded up again
    // by fractional subtraction (e.g. 1 - 0.8 is slightly less than 0.2).
    let point = PRICE_STEP_VND / 100.0;
    let retained = PRICE_STEP_VND - point * margin_pct - point * fee_pct;
    let price = (cost / retained).ceil() * PRICE_STEP_VND;
    positive(Some(price)).unwrap_or_default()
}

/// Margin (share of price) actually kept when selling at `price`.
pub fn margin_at_price(cost: f64, price: f64, fee_pct: f64) -> f64 {
    if !price.is_finite() || price <= 0.0 || !cost.is_finite() || cost < 0.0 || !(0.0..100.0).contains(&fee_pct) {
        return 0.0;
    }
    (price - price * fee_pct / 100.0 - cost) / price * 100.0
}

pub fn compute_pricing(cost_per_unit: f64, b: &BusinessSettings) -> PricingBreakdown {
    let b = b.sanitized();
    let cost = non_negative(Some(cost_per_unit)).unwrap_or_default();
    let fee = b.platform_fee_pct;
    // The UI rejects impossible policies. For callers with invalid stored settings,
    // use a fee-aware break-even quote, never a fictitious target margin.
    let target = if b.margin_pct + fee < 100.0 { b.margin_pct } else { 0.0 };
    let low = price_for_margin(cost, (target - 15.0).max(10.0).min(target), fee);
    let suggested = price_for_margin(cost, target, fee);
    // Keep at least one point for costs in the optional high tier, unless the
    // user's own feasible target is already higher.
    let high_target = (target + 15.0).min(80.0).min(99.0 - fee).max(target);
    let high = price_for_margin(cost, high_target, fee);
    let profit = |p: f64| p - p * fee / 100.0 - cost;
    let market = b.market_price_vnd;
    PricingBreakdown {
        cost_per_unit_vnd: r2(cost),
        price_low_vnd: low,
        price_suggested_vnd: suggested,
        price_high_vnd: high,
        margin_low_pct: r2(margin_at_price(cost, low, fee)),
        margin_pct: r2(margin_at_price(cost, suggested, fee)),
        margin_high_pct: r2(margin_at_price(cost, high, fee)),
        platform_fee_pct: fee,
        profit_per_unit_vnd: r2(profit(suggested)),
        market_price_vnd: market,
        market_margin_pct: market.map(|p| r2(margin_at_price(cost, p, fee))),
        market_profit_vnd: market.map(|p| r2(profit(p))),
        suggested_above_market: market.is_some_and(|p| suggested > p),
        market_below_cost: market.is_some_and(|p| profit(p) < 0.0),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostBreakdown {
    /// Total for the plate. If only the total is measured, the component split is estimated.
    pub filament_g: f64,
    #[serde(default)]
    pub model_g: f64,
    #[serde(default)]
    pub support_g: f64,
    #[serde(default)]
    pub purge_g: f64,
    pub filament_vnd: f64,
    pub kwh: f64,
    pub power_vnd: f64,
    #[serde(default)]
    pub machine_vnd: f64,
    #[serde(default)]
    pub labor_vnd: f64,
    #[serde(default)]
    pub failure_vnd: f64,
    #[serde(default)]
    pub packaging_vnd: f64,
    /// Everything for the plate: material, power, machine, labour, failures and packaging.
    pub total_vnd: f64,
    pub per_unit_vnd: f64,
    pub print_hours: f64,
    pub vat_pct: f64,
    pub watts: f64,
    pub rate_vnd_per_kwh: f64,
    pub source: CostSource,
    pub source_detail: String,
    #[serde(default)]
    pub batch_qty: u32,
    #[serde(default)]
    pub price_per_kg_vnd: f64,
    #[serde(default)]
    pub pricing: PricingBreakdown,
    /// Automatic numbers before any user override, so the UI can show them as placeholders.
    #[serde(default)]
    pub auto_model_g: f64,
    #[serde(default)]
    pub auto_support_g: f64,
    #[serde(default)]
    pub auto_hours: f64,
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub struct CostInputs<'a> {
    pub est: &'a CostEstimate,
    pub material: Material,
    pub price_override_vnd: Option<f64>,
    pub prices: &'a PriceStore,
    pub cal: &'a CalibrationStore,
    pub slicer: Option<&'a SlicerMetrics>,
    pub power: &'a PowerSettings,
    pub overrides: &'a CostOverrides,
    pub business: &'a BusinessSettings,
    /// Embedded 3MF metrics describe whatever preset the file was sliced with; once the
    /// preset changes they no longer apply. The caller must filter stale live slices.
    pub ignore_embedded_metrics: bool,
}

/// Legacy entry: material + electricity only (no overrides, no shop costs, no margin).
pub fn compute_cost_breakdown(
    est: &CostEstimate,
    material: Material,
    price_override_vnd: Option<f64>,
    prices: &PriceStore,
    cal: &CalibrationStore,
    slicer: Option<&SlicerMetrics>,
    power: &PowerSettings,
) -> CostBreakdown {
    compute_cost_full(&CostInputs {
        est,
        material,
        price_override_vnd,
        prices,
        cal,
        slicer,
        power,
        overrides: &CostOverrides::default(),
        business: &BusinessSettings::zero(),
        ignore_embedded_metrics: false,
    })
}

/// Source priority: user override > live slicer > embedded 3MF metrics (only while the preset is
/// unchanged) > calibrated estimate > heuristic estimate. Slicer/3MF figures are for one copy as
/// loaded, so they scale by the batch; estimator and override figures are already plate totals.
pub fn compute_cost_full(i: &CostInputs) -> CostBreakdown {
    let est = i.est;
    let batch_n = est.batch_qty.max(1);
    let batch = batch_n as f64;
    let est_g = non_negative(Some(est.total_g)).unwrap_or_default();
    let est_h = non_negative(Some(est.total_print_hours)).unwrap_or_default();
    let support = non_negative(Some(est.support_g)).unwrap_or_default().min(est_g);
    let purge = non_negative(Some(est.purge_g)).unwrap_or_default().min(est_g - support);

    let metrics = i.slicer.filter(|m| {
        (m.source_label == crate::slicer::LIVE_SLICE_LABEL || !i.ignore_embedded_metrics)
            && positive(Some(m.filament_g * batch)).is_some()
    });
    let (base_total_g, base_h, source, detail) = match metrics {
        Some(m) => {
            (
                m.filament_g * batch,
                positive(Some(m.print_hours * batch)).unwrap_or(est_h),
                if m.source_label == crate::slicer::LIVE_SLICE_LABEL { CostSource::Slicer } else { CostSource::SlicerMetadata3mf },
                m.source_label.clone(),
            )
        }
        None => {
            let f = i.cal.factor(i.material.process_class(), est.layer_height_mm);
            let note = if i.slicer.is_some() { "; stale or invalid slicer metrics ignored" } else { "" };
            if f == CalFactor::default() {
                (est_g, est_h, CostSource::Estimate, format!("heuristic estimate{note}"))
            } else {
                (
                    est_g * f.grams,
                    est_h * f.hours,
                    CostSource::Calibrated,
                    format!("calibrated x{:.3} g, x{:.3} h{note}", f.grams, f.hours),
                )
            }
        }
    };
    // Measured totals already include purge. Use estimated shares only to partition them.
    let split = |total: f64| {
        let scale = if est_g > 0.0 { total / est_g } else { 0.0 };
        let support_g = support * scale;
        let purge_g = purge * scale;
        ((total - support_g - purge_g).max(0.0), support_g, purge_g)
    };
    let (base_model_g, base_support_g, base_purge_g) = split(base_total_g);
    let ov = i.overrides;
    let ov_total = positive(ov.total_g);
    let ov_hours = positive(ov.hours);
    let hours = ov_hours.unwrap_or(base_h);
    let mut fields = Vec::new();
    let (model_g, support_g, purge_g, grams) = if let Some(total) = ov_total {
        fields.push("total g");
        let (model, support, purge) = split(total);
        (model, support, purge, total)
    } else {
        let ov_model = non_negative(ov.model_g);
        let ov_support = non_negative(ov.support_g);
        if ov_model.is_some() { fields.push("model g"); }
        if ov_support.is_some() { fields.push("support g"); }
        let model = ov_model.unwrap_or(base_model_g);
        let support = ov_support.unwrap_or(base_support_g);
        let grams = if ov_model.is_none() && ov_support.is_none() {
            base_total_g
        } else {
            model + support + base_purge_g
        };
        (model, support, base_purge_g, grams)
    };
    if ov_hours.is_some() { fields.push("hours"); }
    let (source, source_detail) = if fields.is_empty() {
        (source, detail)
    } else {
        (CostSource::Override, format!("manual override ({}); rest: {detail}", fields.join(", ")))
    };

    let b = i.business.sanitized();
    let price = positive(ov.price_per_kg)
        .or_else(|| positive(i.price_override_vnd))
        .unwrap_or_else(|| i.prices.price_per_kg(i.material));
    let defaults = PowerSettings::default();
    let rate = non_negative(Some(i.power.tariff.vnd_per_kwh())).unwrap_or(defaults.tariff.vnd_per_kwh());
    let watts = non_negative(Some(i.power.printer_watts)).unwrap_or(defaults.printer_watts);
    let vat_pct = non_negative(Some(i.power.vat_pct)).unwrap_or(defaults.vat_pct);
    let kwh = watts / 1000.0 * hours;
    let filament_vnd = grams / 1000.0 * price;
    let power_vnd = kwh * rate * (1.0 + vat_pct / 100.0);
    let machine_vnd = hours * b.machine_vnd_per_hour;
    // Expected failed attempts before one success: p / (1 - p).
    let failure_vnd = (filament_vnd + power_vnd + machine_vnd) * b.failure_pct / (100.0 - b.failure_pct);
    let labor_vnd = b.labor_minutes / 60.0 * b.labor_vnd_per_hour;
    let packaging_vnd = b.packaging_vnd * batch;
    let total = filament_vnd + power_vnd + machine_vnd + failure_vnd + labor_vnd + packaging_vnd;
    let per_unit = total / batch;
    CostBreakdown {
        filament_g: r2(grams),
        model_g: r2(model_g),
        support_g: r2(support_g),
        purge_g: r2(purge_g),
        filament_vnd: r2(filament_vnd),
        kwh: r2(kwh),
        power_vnd: r2(power_vnd),
        machine_vnd: r2(machine_vnd),
        labor_vnd: r2(labor_vnd),
        failure_vnd: r2(failure_vnd),
        packaging_vnd: r2(packaging_vnd),
        total_vnd: r2(total),
        per_unit_vnd: r2(per_unit),
        print_hours: r2(hours),
        vat_pct,
        watts,
        rate_vnd_per_kwh: rate,
        source,
        source_detail,
        batch_qty: batch_n,
        price_per_kg_vnd: price,
        pricing: compute_pricing(per_unit, &b),
        auto_model_g: r2(base_model_g),
        auto_support_g: r2(base_support_g),
        auto_hours: r2(base_h),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn est(g: f64, h: f64) -> CostEstimate {
        CostEstimate {
            material: "PLA+".into(),
            layer_height_mm: 0.16,
            batch_qty: 1,
            part_g: g,
            support_g: 0.0,
            purge_g: 0.0,
            total_g: g,
            per_unit_g: g,
            waste_pct: 0.0,
            extrusion_minutes: h * 60.0,
            cfs_swap_minutes: 0.0,
            total_print_minutes: h * 60.0,
            total_print_hours: h,
            total_cost_vnd: 0.0,
            cost_per_unit_vnd: 0.0,
            warnings: vec![],
        }
    }

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("invora-costing-{}-{name}", std::process::id())).join("x.json")
    }

    #[test]
    fn filament_and_power_math() {
        let p = PowerSettings { printer_watts: 150.0, tariff: EvnTariff::Tier4, vat_pct: 8.0 };
        let b = compute_cost_breakdown(
            &est(100.0, 10.0), Material::PlaPlus, Some(165_000.0),
            &PriceStore::default(), &CalibrationStore::default(), None, &p,
        );
        assert_eq!(b.filament_vnd, 16_500.0);
        assert_eq!(b.kwh, 1.5);
        assert_eq!(b.power_vnd, 5598.72);
        assert_eq!(b.total_vnd, 22_098.72);
        assert_eq!(b.source, CostSource::Estimate);
    }

    #[test]
    fn catalog_covers_materials_and_matches_defaults() {
        assert_eq!(filament_catalog().len(), 13);
        for s in filament_catalog() {
            assert_eq!(s.default_vnd_per_kg, s.material.default_price_per_kg_vnd(), "{}", s.name);
            assert!(s.min_vnd_per_kg <= s.default_vnd_per_kg && s.default_vnd_per_kg <= s.max_vnd_per_kg);
        }
    }

    #[test]
    fn calibration_ema_and_guards() {
        let mut c = CalibrationStore::default();
        c.record_actual("PLA", 0.16, 100.0, 110.0, 0.0, 5.0);
        let f = c.factor("PLA", 0.16);
        assert!((f.grams - 1.035).abs() < 1e-12); // 0.65*1 + 0.35*1.1
        assert_eq!(f.hours, 1.0); // est_h == 0 ignored
        for (e, a) in [(0.0, 50.0), (100.0, 0.0), (-1.0, 50.0), (100.0, -5.0)] {
            c.record_actual("PLA", 0.16, e, a, e, a);
        }
        assert_eq!(c.factor("PLA", 0.16).grams, f.grams);
        for _ in 0..50 {
            c.record_actual("PLA", 0.16, 1.0, 100.0, 1.0, 0.001);
        }
        let f = c.factor("PLA", 0.16);
        assert!((f.grams - 2.0).abs() < 1e-9 && (f.hours - 0.5).abs() < 1e-9);

        // calibrated factor is applied when no slicer data exists
        let b = compute_cost_breakdown(
            &est(100.0, 10.0), Material::Pla, None,
            &PriceStore::default(), &c, None, &PowerSettings::default(),
        );
        assert_eq!((b.source, b.filament_g, b.print_hours), (CostSource::Calibrated, 200.0, 5.0));
    }

    #[test]
    fn slicer_metrics_win_and_zero_time_falls_back() {
        let m = SlicerMetrics { filament_g: 50.0, filament_mm: None, print_hours: 0.0, source_label: "slice_info.config".into() };
        let b = compute_cost_breakdown(
            &est(100.0, 4.0), Material::Pla, None,
            &PriceStore::default(), &CalibrationStore::default(), Some(&m), &PowerSettings::default(),
        );
        assert_eq!((b.source, b.filament_g, b.print_hours), (CostSource::SlicerMetadata3mf, 50.0, 4.0));
    }

    #[test]
    fn atomic_save_reload_and_corrupt_fallback() {
        let path = tmp("cal");
        let mut c = CalibrationStore::default();
        c.record_actual("PETG", 0.2, 100.0, 120.0, 2.0, 3.0);
        c.save_at(&path).unwrap();
        assert_eq!(CalibrationStore::load_at(&path), c);
        assert!(!path.with_extension("json.tmp").exists());

        let mut p = PriceStore::default();
        p.set(Material::Tpu, 333_000.0);
        let ppath = path.with_file_name("prices.json");
        p.save_at(&ppath).unwrap();
        assert_eq!(PriceStore::load_at(&ppath).price_per_kg(Material::Tpu), 333_000.0);

        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(CalibrationStore::load_at(&path), CalibrationStore::default());
        assert_eq!(CalibrationStore::load_at(&path.with_file_name("missing.json")), CalibrationStore::default());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    fn est_support(total: f64, support: f64, h: f64, batch: u32) -> CostEstimate {
        CostEstimate { support_g: support, part_g: total - support, batch_qty: batch, ..est(total, h) }
    }

    fn full(est: &CostEstimate, ov: &CostOverrides, biz: &BusinessSettings, slicer: Option<&SlicerMetrics>, ignore: bool) -> CostBreakdown {
        compute_cost_full(&CostInputs {
            est,
            material: Material::PlaPlus,
            price_override_vnd: Some(165_000.0),
            prices: &PriceStore::default(),
            cal: &CalibrationStore::default(),
            slicer,
            power: &PowerSettings { printer_watts: 150.0, tariff: EvnTariff::Tier4, vat_pct: 8.0 },
            overrides: ov,
            business: biz,
            ignore_embedded_metrics: ignore,
        })
    }

    #[test]
    fn overrides_replace_support_grams_and_hours() {
        // Analyzer says 20 g incl. 5 g support in 2 h; the real plate used 40 g of support in 3 h.
        let e = est_support(20.0, 5.0, 2.0, 1);
        let auto = full(&e, &CostOverrides::default(), &BusinessSettings::zero(), None, false);
        assert_eq!((auto.model_g, auto.support_g, auto.filament_g, auto.print_hours), (15.0, 5.0, 20.0, 2.0));
        assert_eq!(auto.source, CostSource::Estimate);

        let ov = CostOverrides { support_g: Some(40.0), hours: Some(3.0), ..Default::default() };
        let b = full(&e, &ov, &BusinessSettings::zero(), None, false);
        assert_eq!((b.model_g, b.support_g, b.filament_g, b.print_hours), (15.0, 40.0, 55.0, 3.0));
        assert_eq!(b.source, CostSource::Override);
        assert!(b.source_detail.contains("support g") && b.source_detail.contains("hours"));
        assert_eq!(b.filament_vnd, 55.0 * 165.0);
        assert_eq!(b.kwh, 0.45);
        // Automatic numbers stay visible for the UI placeholders.
        assert_eq!((b.auto_model_g, b.auto_support_g, b.auto_hours), (15.0, 5.0, 2.0));
    }

    #[test]
    fn plate_total_supersedes_components_and_clears_back_to_auto() {
        let e = CostEstimate { purge_g: 2.0, part_g: 15.0, ..est_support(22.0, 5.0, 2.0, 4) };
        let ov = serde_json::from_str(r#"{"total_g":40,"model_g":99,"support_g":30,"hours":3}"#).unwrap();
        let b = full(&e, &ov, &BusinessSettings::zero(), None, false);
        assert_eq!((b.filament_g, b.filament_vnd, b.print_hours), (40.0, 6_600.0, 3.0));
        assert_eq!((b.auto_model_g, b.auto_support_g, b.auto_hours), (15.0, 5.0, 2.0));
        assert!(b.source_detail.contains("total g") && !b.source_detail.contains("model g"));
        let auto = full(&e, &CostOverrides::default(), &BusinessSettings::zero(), None, false);
        assert_eq!((auto.model_g, auto.support_g, auto.filament_g), (15.0, 5.0, 22.0));
    }

    #[test]
    fn component_overrides_keep_purge_once_even_with_sliced_totals() {
        let e = CostEstimate { purge_g: 2.0, part_g: 15.0, ..est_support(22.0, 5.0, 2.0, 1) };
        let ov = CostOverrides { model_g: Some(20.0), support_g: Some(0.0), ..Default::default() };
        let b = full(&e, &ov, &BusinessSettings::zero(), None, false);
        assert_eq!((b.filament_g, b.purge_g), (22.0, 2.0));
        let m = SlicerMetrics { filament_g: 44.0, filament_mm: None, print_hours: 2.0, source_label: crate::slicer::LIVE_SLICE_LABEL.into() };
        let sliced = full(&e, &ov, &BusinessSettings::zero(), Some(&m), false);
        assert_eq!((sliced.auto_model_g, sliced.auto_support_g, sliced.purge_g, sliced.filament_g), (30.0, 10.0, 4.0, 24.0));
    }

    #[test]
    fn invalid_slicer_readings_and_power_do_not_poison_quotes() {
        let m = SlicerMetrics { filament_g: f64::NAN, filament_mm: None, print_hours: f64::INFINITY, source_label: crate::slicer::LIVE_SLICE_LABEL.into() };
        let power = PowerSettings { printer_watts: -5.0, tariff: EvnTariff::Custom(f64::INFINITY), vat_pct: f64::NAN };
        let b = compute_cost_breakdown(
            &est(100.0, 4.0), Material::PlaPlus, None, &PriceStore::default(),
            &CalibrationStore::default(), Some(&m), &power,
        );
        assert_eq!((b.source, b.filament_g, b.print_hours), (CostSource::Estimate, 100.0, 4.0));
        assert!(b.total_vnd.is_finite() && b.total_vnd >= 16_500.0);
        assert!(b.power_vnd >= 0.0 && b.rate_vnd_per_kwh.is_finite() && b.vat_pct.is_finite());
    }

    #[test]
    fn invalid_overrides_are_ignored_and_zero_support_is_allowed() {
        let e = est_support(20.0, 5.0, 2.0, 1);
        let junk = CostOverrides { total_g: Some(f64::INFINITY), model_g: Some(f64::NAN), support_g: Some(-3.0), hours: Some(0.0), price_per_kg: Some(-1.0) };
        let b = full(&e, &junk, &BusinessSettings::zero(), None, false);
        assert_eq!((b.source, b.filament_g, b.print_hours, b.price_per_kg_vnd), (CostSource::Estimate, 20.0, 2.0, 165_000.0));
        let none = CostOverrides { support_g: Some(0.0), ..Default::default() };
        let b = full(&e, &none, &BusinessSettings::zero(), None, false);
        assert_eq!((b.source, b.filament_g), (CostSource::Override, 15.0));
        let price = CostOverrides { price_per_kg: Some(200_000.0), ..Default::default() };
        assert_eq!(full(&e, &price, &BusinessSettings::zero(), None, false).filament_vnd, 20.0 * 200.0);
    }

    #[test]
    fn slicer_metrics_are_per_copy_and_scale_with_batch() {
        let m = SlicerMetrics { filament_g: 50.0, filament_mm: None, print_hours: 2.0, source_label: crate::slicer::LIVE_SLICE_LABEL.into() };
        let one = full(&est_support(1.0, 0.0, 1.0, 1), &CostOverrides::default(), &BusinessSettings::zero(), Some(&m), false);
        let four = full(&est_support(1.0, 0.0, 1.0, 4), &CostOverrides::default(), &BusinessSettings::zero(), Some(&m), false);
        assert_eq!((four.filament_g, four.print_hours), (200.0, 8.0));
        assert_eq!(four.source, CostSource::Slicer);
        // The per-unit price must not shrink just because the batch grew.
        assert_eq!(four.per_unit_vnd, one.per_unit_vnd);
    }

    #[test]
    fn stale_embedded_metrics_are_ignored_but_live_slices_are_not() {
        let e = est_support(100.0, 0.0, 4.0, 1);
        let embedded = SlicerMetrics { filament_g: 50.0, filament_mm: None, print_hours: 1.0, source_label: "slice_info.config".into() };
        let b = full(&e, &CostOverrides::default(), &BusinessSettings::zero(), Some(&embedded), true);
        assert_eq!((b.source, b.filament_g, b.print_hours), (CostSource::Estimate, 100.0, 4.0));
        assert!(b.source_detail.contains("ignored"));
        let live = SlicerMetrics { source_label: crate::slicer::LIVE_SLICE_LABEL.into(), ..embedded };
        let b = full(&e, &CostOverrides::default(), &BusinessSettings::zero(), Some(&live), true);
        assert_eq!((b.source, b.filament_g), (CostSource::Slicer, 50.0));
    }

    #[test]
    fn shop_costs_stack_on_top_of_material_and_power() {
        let e = est(100.0, 10.0); // 16 500 filament + 5 598.72 power (see filament_and_power_math)
        let biz = BusinessSettings {
            machine_vnd_per_hour: 3_000.0,
            labor_vnd_per_hour: 30_000.0,
            labor_minutes: 10.0,
            failure_pct: 10.0,
            packaging_vnd: 2_000.0,
            ..BusinessSettings::zero()
        };
        let b = full(&e, &CostOverrides::default(), &biz, None, false);
        assert_eq!(b.machine_vnd, 30_000.0);
        assert_eq!(b.labor_vnd, 5_000.0);
        assert_eq!(b.packaging_vnd, 2_000.0);
        // One failed attempt per nine successes. Labor and packaging are charged once.
        assert_eq!(b.failure_vnd, 5_788.75);
        assert_eq!(b.total_vnd, 64_887.47);
        // Legacy entry point keeps the old material + electricity figure.
        let legacy = compute_cost_breakdown(
            &e, Material::PlaPlus, Some(165_000.0), &PriceStore::default(), &CalibrationStore::default(), None,
            &PowerSettings { printer_watts: 150.0, tariff: EvnTariff::Tier4, vat_pct: 8.0 },
        );
        assert_eq!(legacy.total_vnd, 22_098.72);
    }

    #[test]
    fn packaging_scales_with_batch_but_labor_is_per_plate() {
        let biz = BusinessSettings { labor_vnd_per_hour: 60_000.0, labor_minutes: 30.0, packaging_vnd: 1_000.0, ..BusinessSettings::zero() };
        let b = full(&est_support(40.0, 0.0, 2.0, 4), &CostOverrides::default(), &biz, None, false);
        assert_eq!((b.labor_vnd, b.packaging_vnd, b.batch_qty), (30_000.0, 4_000.0, 4));
        assert_eq!(b.per_unit_vnd, r2(b.total_vnd / 4.0));
    }

    #[test]
    fn high_margin_prices_do_not_overround_or_cap_the_denominator() {
        assert_eq!(price_for_margin(10_000.0, 80.0, 0.0), 50_000.0);
        assert_eq!(price_for_margin(10_000.0, 90.0, 8.0), 500_000.0);
        assert_eq!(price_for_margin(10_000.01, 90.0, 8.0), 501_000.0);
        assert_eq!(price_for_margin(1_100.0, 90.0, 8.9), 100_000.0);
        let b = BusinessSettings { margin_pct: 90.0, platform_fee_pct: 8.0, ..BusinessSettings::zero() };
        let p = compute_pricing(10_000.0, &b);
        assert_eq!((p.price_suggested_vnd, p.margin_pct, p.profit_per_unit_vnd), (500_000.0, 90.0, 450_000.0));
    }

    #[test]
    fn infeasible_margin_never_produces_an_unattainable_label() {
        for fee in [10.0, 20.0] {
            assert_eq!(price_for_margin(10_000.0, 90.0, fee), 0.0);
            let b = BusinessSettings { margin_pct: 90.0, platform_fee_pct: fee, ..BusinessSettings::zero() };
            let p = compute_pricing(10_000.0, &b);
            assert!(p.price_low_vnd <= p.price_suggested_vnd && p.price_suggested_vnd <= p.price_high_vnd);
            assert!(p.margin_high_pct + fee < 100.0 && p.margin_pct + fee < 100.0);
        }
        let b = BusinessSettings { margin_pct: 60.0, platform_fee_pct: 25.0, ..BusinessSettings::zero() };
        let p = compute_pricing(10_000.0, &b);
        assert_eq!(p.price_suggested_vnd, 67_000.0);
        // 75% + 25% is impossible. The high tier leaves at least one point for costs.
        assert_eq!((p.price_high_vnd, p.margin_high_pct), (1_000_000.0, 74.0));
    }

    #[test]
    fn selling_price_follows_margin_fee_and_market() {
        // margin is a share of price: cost 10 000 at 50% -> 20 000
        assert_eq!(price_for_margin(10_000.0, 50.0, 0.0), 20_000.0);
        // 10% marketplace fee on top: 10 000 / 0.4
        assert_eq!(price_for_margin(10_000.0, 50.0, 10.0), 25_000.0);
        // always rounds up to the next 1 000 VND
        assert_eq!(price_for_margin(12_345.0, 50.0, 0.0), 25_000.0);
        // absurd margins cannot divide by ~0
        assert!(price_for_margin(10_000.0, 90.0, 50.0).is_finite());
        assert!((margin_at_price(10_000.0, 20_000.0, 0.0) - 50.0).abs() < 1e-9);
        assert!((margin_at_price(10_000.0, 25_000.0, 10.0) - 50.0).abs() < 1e-9);

        let biz = BusinessSettings { margin_pct: 40.0, platform_fee_pct: 5.0, market_price_vnd: Some(30_000.0), ..BusinessSettings::zero() };
        let p = compute_pricing(15_000.0, &biz);
        assert!(p.price_low_vnd <= p.price_suggested_vnd && p.price_suggested_vnd <= p.price_high_vnd);
        assert_eq!((p.margin_low_pct, p.margin_pct, p.margin_high_pct), (26.82, 41.43, 55.53));
        let market = compute_pricing(10_000.0, &BusinessSettings { market_price_vnd: Some(18_000.0), ..biz });
        assert_eq!((market.price_suggested_vnd, market.margin_pct), (19_000.0, 42.37));
        assert_eq!((market.market_profit_vnd, market.market_margin_pct), (Some(7_100.0), Some(39.44)));
        assert_eq!(p.price_suggested_vnd, 28_000.0); // 15 000 / 0.55 = 27 273
        assert!(!p.suggested_above_market && !p.market_below_cost);
        assert!(p.market_margin_pct.unwrap() > 40.0);

        let cheap = compute_pricing(15_000.0, &BusinessSettings { market_price_vnd: Some(14_000.0), ..biz });
        assert!(cheap.market_below_cost && cheap.market_margin_pct.unwrap() < 0.0);
        let dear = compute_pricing(15_000.0, &BusinessSettings { market_price_vnd: Some(20_000.0), ..biz });
        assert!(dear.suggested_above_market && !dear.market_below_cost);
    }

    #[test]
    fn business_settings_round_trip_and_sanitize() {
        let path = tmp("biz");
        let b = BusinessSettings { margin_pct: 35.0, market_price_vnd: Some(99_000.0), ..Default::default() };
        b.save_at(&path).unwrap();
        assert_eq!(BusinessSettings::load_at(&path), b);

        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(BusinessSettings::load_at(&path), BusinessSettings::default());
        // partial file keeps defaults for the missing fields
        std::fs::write(&path, r#"{"margin_pct": 20.0}"#).unwrap();
        let loaded = BusinessSettings::load_at(&path);
        assert_eq!((loaded.margin_pct, loaded.failure_pct), (20.0, BusinessSettings::default().failure_pct));

        let bad = BusinessSettings { margin_pct: f64::NAN, failure_pct: -5.0, labor_minutes: 1e12, market_price_vnd: Some(-1.0), ..Default::default() }.sanitized();
        assert_eq!((bad.margin_pct, bad.failure_pct, bad.labor_minutes, bad.market_price_vnd), (0.0, 0.0, 1e5, None));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
