import React, { useEffect, useState } from "react";
import { ChevronDown, ChevronUp, ClipboardCheck, Cpu, RotateCcw, Save, Tag, Wrench, Zap } from "lucide-react";
import type {
  BusinessSettings,
  CatalogItemDto,
  CostBreakdown,
  CostOverrides,
  EvnTariff,
  Lang,
  PowerSettings,
  PresetRequest,
} from "../lib/types";
import { DEFAULT_BUSINESS_SETTINGS, DEFAULT_COST_OVERRIDES } from "../lib/types";
import { COPY, formatHours, formatNumber, formatVnd } from "../lib/i18n";
import {
  SegmentedControl,
  SliderRow,
  StatusBadge,
  StudioButton,
} from "../components/StudioPrimitives";

interface CostTabProps {
  cost: CostBreakdown;
  refreshing?: boolean;
  quoteError?: string | null;
  onEditPreset?: () => void;
  req: PresetRequest;
  power: PowerSettings;
  catalog: CatalogItemDto[];
  evnEffective: string;
  slicerName: string | null;
  splitBasis?: boolean;
  slicing: boolean;
  lang: Lang;
  onUpdateReq: (patch: Partial<PresetRequest>) => void;
  onUpdatePower: (patch: Partial<PowerSettings>) => void;
  onRunSlicer: () => void;
  onSavePrices: (prices: Record<string, number>) => void;
  overrides?: CostOverrides;
  business?: BusinessSettings;
  onChangeInputs?: (overrides: CostOverrides, business: BusinessSettings) => void;
  onRecordActual?: (grams: number, hours: number) => void;
}

interface QuoteLimits {
  nullable?: boolean;
  positive?: boolean;
  max?: number;
  sumWith?: number;
}

export function readQuoteField(text: string, { nullable, positive, max, sumWith }: QuoteLimits) {
  if (!text.trim()) return nullable ? null : 0;
  const n = Number(text);
  if (!Number.isFinite(n) || n < 0 || (positive && n === 0) || n > Number.MAX_SAFE_INTEGER) return 'invalidNumber';
  if (max != null && n > max) return 'aboveMax';
  if (sumWith != null && n + sumWith >= 100) return 'invalidTarget';
  return n;
}

/** Commit on blur/Enter, never silently quote a different number than the one shown. */
const NumField: React.FC<QuoteLimits & {
  lang: Lang;
  label: string;
  value: number | null;
  placeholder?: string;
  step?: number;
  disabled?: boolean;
  onCommit: (v: number | null) => void;
}> = ({ lang, label, value, placeholder, step = 1, disabled, onCommit, ...limits }) => {
  const t = COPY[lang].cost;
  const display = String(value ?? '');
  const [draft, setDraft] = useState(display);
  const [error, setError] = useState('');
  useEffect(() => { setDraft(display); setError(''); }, [display, disabled, limits.sumWith, lang]);
  const commit = (input: HTMLInputElement) => {
    const n = input.validity.badInput ? 'invalidNumber' : readQuoteField(input.value, limits);
    if (typeof n === 'string') {
      setDraft(display);
      setError(n === 'aboveMax' ? `${t.aboveMax} ${limits.max}` : n === 'invalidTarget' ? `${t.invalidTarget} ${t.unchanged}` : t[n]);
      return;
    }
    setDraft(String(n ?? ''));
    if (n !== value) onCommit(n);
  };
  return (
    <label className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1 text-xs">
      <span className="min-w-0 flex-1" style={{ color: disabled ? "var(--studio-ink-muted)" : "var(--studio-ink-secondary)" }}>{label}</span>
      <input
        type="number"
        inputMode="decimal"
        min={0}
        max={limits.max}
        disabled={disabled}
        step={step}
        value={draft}
        placeholder={placeholder}
        aria-label={label}
        onChange={(e) => { setDraft(e.target.value); setError(''); }}
        onBlur={(e) => commit(e.currentTarget)}
        onKeyDown={(e) => e.key === "Enter" && (e.currentTarget as HTMLInputElement).blur()}
        className="font-mono-num w-28 px-2.5 py-1 rounded-md border text-right text-xs shrink-0 disabled:opacity-50"
        style={{
          background: "var(--studio-surface)",
          borderColor: "var(--studio-border-strong)",
          color: "var(--studio-ink)",
        }}
      />
      {error && <span role="alert" className="w-full" style={{ color: 'var(--studio-warn)' }}>{error}</span>}
    </label>
  );
};

const SectionTitle: React.FC<{ icon: React.ReactNode; children: React.ReactNode }> = ({ icon, children }) => (
  <span className="text-xs font-semibold flex items-center gap-1.5" style={{ color: "var(--studio-ink)" }}>
    {icon}
    {children}
  </span>
);

const EVN_TIERS: { id: string; tariff: EvnTariff; n: number | null; rate: string }[] = [
  { id: "Tier1", tariff: "Tier1", n: 1, rate: "1.901" },
  { id: "Tier2", tariff: "Tier2", n: 2, rate: "2.289" },
  { id: "Tier3", tariff: "Tier3", n: 3, rate: "2.894" },
  { id: "Tier4", tariff: "Tier4", n: 4, rate: "3.456" },
  { id: "Tier5", tariff: "Tier5", n: 5, rate: "3.844" },
  { id: "Commercial", tariff: "Commercial", n: null, rate: "3.117" },
];

export const CostTab: React.FC<CostTabProps> = ({
  cost,
  req,
  power,
  catalog,
  evnEffective,
  slicerName,
  splitBasis = false,
  refreshing = false,
  quoteError,
  onEditPreset,
  slicing,
  lang,
  onUpdateReq,
  onUpdatePower,
  onRunSlicer,
  onSavePrices,
  overrides = DEFAULT_COST_OVERRIDES,
  business = DEFAULT_BUSINESS_SETTINGS,
  onChangeInputs,
  onRecordActual,
}) => {
  const t = COPY[lang].cost;
  const [actualG, setActualG] = useState("");
  const [actualH, setActualH] = useState("");
  useEffect(() => { setActualG(''); setActualH(''); }, [req.batch_qty]);
  const setOverrides = (patch: Partial<CostOverrides>) => onChangeInputs?.({ ...overrides, ...patch }, business);
  const setBusiness = (patch: Partial<BusinessSettings>) => onChangeInputs?.(overrides, { ...business, ...patch });
  const totalSet = overrides.total_g != null;
  const hasOverride = Object.values(overrides).some(value => value != null);
  const invalidTarget = business.margin_pct + business.platform_fee_pct >= 100;
  const auto = (v?: number, digits = 1) => !refreshing && v != null ? `${t.autoPrefix} ${formatNumber(v, digits)}` : undefined;
  const pricing = cost.pricing;
  const actualNum = { g: Number(actualG), h: Number(actualH) };
  const canRecord = !!onRecordActual && !refreshing && [actualNum.g, actualNum.h].every(n => n > 0 && n <= Number.MAX_SAFE_INTEGER);
  const extraLines = ([
    [t.breakdownMachine, cost.machine_vnd],
    [t.breakdownFailure, cost.failure_vnd],
    [t.breakdownLabor, cost.labor_vnd],
    [t.breakdownPackaging, cost.packaging_vnd],
  ] as [string, number | undefined][]).filter(([, v]) => (v ?? 0) > 0);
  const [catalogOpen, setCatalogOpen] = useState(false);
  const [draftPrices, setDraftPrices] = useState<Record<string, number>>(() =>
    Object.fromEntries(catalog.map((c) => [c.id, c.current_vnd_per_kg])),
  );
  useEffect(() => {
    setDraftPrices(Object.fromEntries(catalog.map((c) => [c.id, c.current_vnd_per_kg])));
  }, [catalog]);

  if (quoteError) return (
    <div role="alert" className="space-y-3 text-sm">
      <strong>{lang === 'vi' ? 'Chưa thể tính giá với preset này.' : 'Cannot quote this preset.'}</strong>
      <p className="break-words">{quoteError}</p>
      <StudioButton variant="primary" onClick={onEditPreset}>{COPY[lang].analyze.goPreset}</StudioButton>
    </div>
  );

  const extraCost = Math.max(0, cost.total_vnd - cost.filament_vnd - cost.power_vnd);
  const portions = [
    { label: t.filament, amount: cost.filament_vnd, color: 'var(--studio-accent)' },
    { label: t.electricity, amount: cost.power_vnd, color: '#52779b' },
    ...(extraLines.length ? [{ label: t.shopTitle, amount: extraCost, color: 'var(--studio-ink-muted)' }] : []),
  ];
  const activeTierId = typeof power.tariff === "string" ? power.tariff : "Custom";

  return (
    <div className="space-y-5">
      {/* Keep sliders mounted while the estimate refreshes. */}
      {refreshing ? <div className="h-40" aria-busy="true"/> : <div
        className="p-4 rounded-xl border space-y-3"
        style={{
          background: "var(--studio-well)",
          borderColor: "var(--studio-border)",
        }}
      >
        <div className="flex items-start justify-between gap-2">
          <div>
            <div className="text-xs font-medium" style={{ color: "var(--studio-ink-secondary)" }}>
              {t.totalCost}
            </div>
            <div
              className="font-mono-num text-2xl font-bold tracking-tight mt-0.5"
              style={{ color: "var(--studio-ink)" }}
            >
              {formatVnd(cost.total_vnd)}
            </div>
          </div>
          <StatusBadge tone={cost.source === "Estimate" ? "accent" : "ok"}>
            {cost.source === "Slicer"
              ? t.sourceSlicer
              : cost.source === "SlicerMetadata3mf"
                ? t.source3mf
                : cost.source === "Calibrated"
                  ? t.sourceCalibrated
                  : cost.source === "Override"
                    ? t.sourceOverride
                    : t.sourceEstimate}
          </StatusBadge>
        </div>

        <div className="space-y-1.5">
          {cost.total_vnd > 0 && <div aria-hidden="true" className="h-2 rounded-full overflow-hidden flex">
            {portions.map(({label, amount, color}) => (
              <div key={label} style={{ width: `${amount * 100 / cost.total_vnd}%`, background: color }} />
            ))}
          </div>}
          <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 text-[11.5px]">
            {portions.map(({label, amount, color}) => (
              <span key={label} className="flex items-center gap-1.5" style={{ color: "var(--studio-ink-secondary)" }}>
                <span className="w-2 h-2 rounded-full" style={{ background: color }} />
                {label}: <strong className="font-mono-num text-[var(--studio-ink)]">{formatVnd(amount)}</strong>
              </span>
            ))}
          </div>
          {extraLines.length > 0 && (
            <div className="grid grid-cols-2 gap-x-3 gap-y-0.5 text-[11.5px]" style={{ color: "var(--studio-ink-secondary)" }}>
              {extraLines.map(([label, v]) => (
                <span key={label}>
                  {label}: <strong className="font-mono-num text-[var(--studio-ink)]">{formatVnd(v!)}</strong>
                </span>
              ))}
            </div>
          )}
        </div>

        {/* 3 crisp inline metrics */}
        <div
          className="grid grid-cols-3 gap-2 pt-2.5 border-t text-xs"
          style={{ borderColor: "var(--studio-border)" }}
        >
          <div>
            <div className="text-[11px]" style={{ color: "var(--studio-ink-muted)" }}>
              {t.filament}
            </div>
            <div className="font-mono-num font-semibold mt-0.5">{formatNumber(cost.filament_g, 1)} g</div>
          </div>
          <div>
            <div className="text-[11px]" style={{ color: "var(--studio-ink-muted)" }}>
              {t.printTime}
            </div>
            <div className="font-mono-num font-semibold mt-0.5">{formatHours(cost.print_hours, lang)}</div>
          </div>
          <div>
            <div className="text-[11px]" style={{ color: "var(--studio-ink-muted)" }}>
              {t.electricity}
            </div>
            <div className="font-mono-num font-semibold mt-0.5">{formatNumber(cost.kwh, 2)} kWh</div>
          </div>
        </div>
        {!totalSet && cost.model_g != null && (
          <div className="flex flex-wrap gap-x-3 text-[11px]" style={{ color: 'var(--studio-ink-secondary)' }}>
            <span>{t.model}: {formatNumber(cost.model_g)} g</span>
            <span>Support: {formatNumber(cost.support_g ?? 0)} g</span>
            <span>{t.purge}: {formatNumber(cost.purge_g ?? 0)} g</span>
          </div>
        )}
      </div>}

      {/* Keep the source job stable until its measured grams and hours arrive. */}
      <fieldset disabled={slicing && !splitBasis} className="min-w-0 disabled:opacity-50">
        <SliderRow
          label={t.batch}
          valueLabel={refreshing ? `${req.batch_qty}×` : `${req.batch_qty}× (${formatVnd(cost.per_unit_vnd)} ${t.perUnitSuffix})`}
          min={1}
          max={20}
          step={1}
          value={req.batch_qty}
          onChange={(batch_qty) => onUpdateReq({ batch_qty })}
        />
      </fieldset>

      {/* The source-file slicer would measure a different geometry. */}
      {!splitBasis && <div
        className="flex items-center justify-between gap-3 px-3.5 py-2.5 rounded-xl border text-xs"
        style={{ borderColor: "var(--studio-border)" }}
      >
        <div className="flex items-center gap-2 min-w-0">
          <Cpu className="w-4 h-4 shrink-0" style={{ color: "var(--studio-ink-muted)" }} />
          <span className="break-words" style={{ color: "var(--studio-ink-secondary)" }}>
            {slicerName ? `${slicerName} CLI` : t.noSlicerCli}
          </span>
        </div>
        {slicerName && (
          <StudioButton size="sm" variant="secondary" disabled={slicing || refreshing} onClick={onRunSlicer}>
            {slicing ? t.slicing : t.runSlicer}
          </StudioButton>
        )}
      </div>}

      {onChangeInputs && (
        <fieldset disabled={refreshing} className="space-y-2.5 pt-1 border-t min-w-0" style={{ borderColor: "var(--studio-border)" }}>
          <div className="flex items-center justify-between gap-2">
            <SectionTitle icon={<Wrench className="w-3.5 h-3.5" style={{ color: "var(--studio-accent)" }} />}>
              {t.overrideTitle} <span style={{ color: "var(--studio-ink-muted)" }} className="font-normal">· {t.perPlate}</span>
            </SectionTitle>
            {hasOverride && (
              <StudioButton size="sm" variant="secondary" onClick={() => onChangeInputs(DEFAULT_COST_OVERRIDES, business)}>
                <RotateCcw className="w-3.5 h-3.5" />
                {t.resetAuto}
              </StudioButton>
            )}
          </div>
          <p className="text-[11px] leading-snug" style={{ color: "var(--studio-ink-muted)" }}>{t.overrideHint}</p>
          <NumField lang={lang} nullable positive step={0.1} label={t.totalG} value={overrides.total_g}
            placeholder={refreshing || totalSet ? undefined : `${formatNumber(cost.filament_g)} g`}
            onCommit={(total_g) => setOverrides({ total_g })} />
          <NumField lang={lang} nullable disabled={totalSet} step={0.1} label={t.modelG} value={overrides.model_g}
            placeholder={totalSet ? undefined : auto(cost.auto_model_g)} onCommit={(model_g) => setOverrides({ model_g })} />
          <NumField lang={lang} nullable disabled={totalSet} step={0.1} label={t.supportG} value={overrides.support_g}
            placeholder={totalSet ? undefined : auto(cost.auto_support_g)} onCommit={(support_g) => setOverrides({ support_g })} />
          <NumField lang={lang} nullable positive step={0.1} label={t.hoursLabel} value={overrides.hours}
            placeholder={auto(cost.auto_hours, 2)} onCommit={(hours) => setOverrides({ hours })} />
          <NumField lang={lang} nullable positive step={5000} label={t.priceKg} value={overrides.price_per_kg}
            placeholder={auto(cost.price_per_kg_vnd, 0)} onCommit={(price_per_kg) => setOverrides({ price_per_kg })} />
        </fieldset>
      )}

      {/* Shop costs that sit on top of material and power */}
      {onChangeInputs && (
        <fieldset disabled={refreshing} className="space-y-2.5 pt-1 border-t min-w-0" style={{ borderColor: "var(--studio-border)" }}>
          <SectionTitle icon={<Wrench className="w-3.5 h-3.5" style={{ color: "var(--studio-accent)" }} />}>
            {t.shopTitle}
          </SectionTitle>
          <NumField lang={lang} max={1e7} step={500} label={t.machine} value={business.machine_vnd_per_hour}
            onCommit={(v) => setBusiness({ machine_vnd_per_hour: v ?? 0 })} />
          <NumField lang={lang} max={1e7} step={5000} label={t.labor} value={business.labor_vnd_per_hour}
            onCommit={(v) => setBusiness({ labor_vnd_per_hour: v ?? 0 })} />
          <NumField lang={lang} max={1e5} step={5} label={t.laborMin} value={business.labor_minutes}
            onCommit={(v) => setBusiness({ labor_minutes: v ?? 0 })} />
          <NumField lang={lang} max={90} step={1} label={t.failure} value={business.failure_pct}
            onCommit={(v) => setBusiness({ failure_pct: v ?? 0 })} />
          <NumField lang={lang} max={1e8} step={500} label={t.packaging} value={business.packaging_vnd}
            onCommit={(v) => setBusiness({ packaging_vnd: v ?? 0 })} />
        </fieldset>
      )}

      {onChangeInputs && pricing && (
        <fieldset disabled={refreshing}
          className="min-w-0 p-4 rounded-xl border space-y-3"
          style={{ background: "var(--studio-well)", borderColor: "var(--studio-border)" }}
        >
          <SectionTitle icon={<Tag className="w-3.5 h-3.5" style={{ color: "var(--studio-accent)" }} />}>
            {t.pricingTitle}
          </SectionTitle>
          <NumField lang={lang} max={90} sumWith={business.platform_fee_pct} step={5} label={t.margin} value={business.margin_pct}
            onCommit={(v) => setBusiness({ margin_pct: v ?? 0 })} />
          <NumField lang={lang} max={50} sumWith={business.margin_pct} step={1} label={t.fee} value={business.platform_fee_pct}
            onCommit={(v) => setBusiness({ platform_fee_pct: v ?? 0 })} />
          <NumField lang={lang} nullable positive step={1000} label={t.marketPrice} value={business.market_price_vnd}
            onCommit={(market_price_vnd) => setBusiness({ market_price_vnd })} />
          {invalidTarget && <p role="alert" className="text-xs" style={{ color: 'var(--studio-warn)' }}>{t.invalidTarget}</p>}
          {!invalidTarget && !refreshing && <>
            <table className="w-full text-xs text-right border-t" style={{ borderColor: 'var(--studio-border)' }}>
              <thead className="text-[11px]" style={{ color: 'var(--studio-ink-muted)' }}>
                <tr><th colSpan={2} className="text-left py-1">{t.perUnit}</th><th>{t.achievedMargin}</th></tr>
              </thead>
              <tbody className="font-mono-num">
                {([
                  [t.priceLow, pricing.price_low_vnd, pricing.margin_low_pct],
                  [t.priceSuggested, pricing.price_suggested_vnd, pricing.margin_pct],
                  [t.priceHigh, pricing.price_high_vnd, pricing.margin_high_pct],
                ] as const).map(([label, price, margin]) => (
                  <tr key={label} className={label === t.priceSuggested ? 'font-bold text-[var(--studio-accent-ink)]' : ''}>
                    <th scope="row" className="text-left font-medium py-1">{label}</th>
                    <td className="px-1 [overflow-wrap:anywhere]">{formatVnd(price)}</td>
                    <td>{formatNumber(margin, 2)}%</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <div className="flex flex-wrap justify-between gap-x-3 text-[11.5px]" style={{ color: "var(--studio-ink-secondary)" }}>
              <span>
                {t.costPerUnit}: <strong className="font-mono-num text-[var(--studio-ink)]">{formatVnd(pricing.cost_per_unit_vnd)}</strong>
              </span>
              <span>
                {t.profitPerUnit}: <strong className="font-mono-num text-[var(--studio-ink)]">{formatVnd(pricing.profit_per_unit_vnd)}</strong>
              </span>
            </div>
            {pricing.market_price_vnd != null && pricing.market_margin_pct != null && (
              <div className="space-y-1 text-[11.5px]" style={{ color: "var(--studio-ink-secondary)" }}>
                <div>{t.marketMargin}: <strong className="font-mono-num text-[var(--studio-ink)]">{formatNumber(pricing.market_margin_pct, 2)}%</strong></div>
                {pricing.market_profit_vnd != null && <div>{t.marketProfit}: <strong className="font-mono-num text-[var(--studio-ink)]">{formatVnd(pricing.market_profit_vnd)}</strong></div>}
              </div>
            )}
            {pricing.market_below_cost && (
              <p role="alert" className="text-[11.5px] leading-snug" style={{ color: "var(--studio-danger, #b4412f)" }}>{t.warnBelowCost}</p>
            )}
            {!pricing.market_below_cost && pricing.suggested_above_market && (
              <p role="alert" className="text-[11.5px] leading-snug" style={{ color: "var(--studio-warn, #9a6a12)" }}>{t.warnAboveMarket}</p>
            )}
          </>}
        </fieldset>
      )}

      {/* Real results after printing teach the estimator */}
      {onRecordActual && !splitBasis && (
        <div className="space-y-2.5 pt-1 border-t" style={{ borderColor: "var(--studio-border)" }}>
          <SectionTitle icon={<ClipboardCheck className="w-3.5 h-3.5" style={{ color: "var(--studio-accent)" }} />}>
            {t.actualTitle}
          </SectionTitle>
          <p className="text-[11px] leading-snug" style={{ color: "var(--studio-ink-muted)" }}>{t.actualHint}</p>
          {([
            [t.actualG, actualG, setActualG],
            [t.actualH, actualH, setActualH],
          ] as [string, string, (v: string) => void][]).map(([label, value, set]) => (
            <label key={label} className="flex items-center justify-between gap-2 text-xs">
              <span style={{ color: "var(--studio-ink-secondary)" }}>{label}</span>
              <input
                type="number" min={0} step={0.1} value={value} aria-label={label}
                onChange={(e) => set(e.target.value)}
                className="font-mono-num w-28 px-2.5 py-1 rounded-md border text-right text-xs"
                style={{ background: "var(--studio-surface)", borderColor: "var(--studio-border-strong)", color: "var(--studio-ink)" }}
              />
            </label>
          ))}
          <StudioButton size="sm" variant="secondary" className="w-full" disabled={!canRecord}
            onClick={() => { onRecordActual!(actualNum.g, actualNum.h); setActualG(""); setActualH(""); }}>
            <ClipboardCheck className="w-3.5 h-3.5" />
            {t.recordActual}
          </StudioButton>
        </div>
      )}

      {/* EVN Electricity settings */}
      <fieldset disabled={slicing && !splitBasis} className="min-w-0 space-y-3.5 pt-1 border-t disabled:opacity-50" style={{ borderColor: "var(--studio-border)" }}>
        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-0.5">
          <span className="text-xs font-semibold flex items-center gap-1.5" style={{ color: "var(--studio-ink)" }}>
            <Zap className="w-3.5 h-3.5" style={{ color: "var(--studio-accent)" }} />
            {t.powerTitle}
          </span>
          <span className="text-[11px]" style={{ color: "var(--studio-ink-muted)" }}>
            {evnEffective}
          </span>
        </div>

        <SliderRow
          label={t.watts}
          valueLabel={`${Math.round(power.printer_watts)} W`}
          min={60}
          max={450}
          step={10}
          value={power.printer_watts}
          onChange={(printer_watts) => onUpdatePower({ printer_watts })}
        />

        {/* Clean 3x2 EVN tier grid — zero orphan wrap */}
        <div className="grid grid-cols-3 gap-1.5">
          {EVN_TIERS.map((tier) => {
            const active = activeTierId === tier.id;
            return (
              <button
                key={tier.id}
                type="button"
                onClick={() => onUpdatePower({ tariff: tier.tariff })}
                aria-pressed={active}
                className="studio-btn min-w-0 px-2 py-1.5 rounded-lg border text-left"
                style={{
                  background: active ? "var(--studio-accent-soft)" : "var(--studio-surface)",
                  borderColor: active ? "var(--studio-accent)" : "var(--studio-border)",
                }}
              >
                <div
                  className="text-[11.5px] font-semibold leading-tight"
                  style={{ color: active ? "var(--studio-accent-ink)" : "var(--studio-ink)" }}
                >
                  {tier.n == null ? t.commercial : t.tier(tier.n)}
                </div>
                <div className="font-mono-num text-[10.5px] leading-tight break-words" style={{ color: "var(--studio-ink-muted)" }}>
                  {tier.rate} ₫/kWh
                </div>
              </button>
            );
          })}
        </div>

        <div className="space-y-1.5">
          <span className="text-xs font-medium block" style={{ color: "var(--studio-ink-secondary)" }}>
            {t.vat}
          </span>
          <SegmentedControl<string>
            compact
            options={[
              { value: "8", label: t.vat8 },
              { value: "10", label: t.vat10 },
              { value: "0", label: t.vat0 },
            ]}
            value={String(Math.round(power.vat_pct))}
            onChange={(v) => onUpdatePower({ vat_pct: Number(v) })}
          />
        </div>
      </fieldset>

      {/* Collapsible 13-material VN filament price table */}
      <div className="border rounded-xl overflow-hidden" style={{ borderColor: "var(--studio-border)" }}>
        <button
          type="button"
          onClick={() => setCatalogOpen((o) => !o)}
          className="studio-btn w-full flex items-center justify-between px-3.5 py-2.5 text-xs font-semibold"
          style={{ background: "var(--studio-well)", color: "var(--studio-ink)" }}
        >
          <span>{t.catalogTitle}</span>
          {catalogOpen ? <ChevronUp className="w-4 h-4" /> : <ChevronDown className="w-4 h-4" />}
        </button>

        {catalogOpen && (
          <div className="p-3 space-y-2">
            {catalog.map((c) => (
              <div key={c.id} className="flex items-center justify-between gap-2 text-xs">
                <div className="min-w-0">
                  <div className="font-medium truncate">{c.name}</div>
                  <div className="font-mono-num text-[10.5px]" style={{ color: "var(--studio-ink-muted)" }}>
                    {(c.min_vnd_per_kg / 1000).toFixed(0)}k–{(c.max_vnd_per_kg / 1000).toFixed(0)}k ₫
                  </div>
                </div>
                <input
                  type="number"
                  step={5000}
                  value={draftPrices[c.id] ?? c.current_vnd_per_kg}
                  onChange={(e) =>
                    setDraftPrices((prev) => ({
                      ...prev,
                      [c.id]: Number(e.target.value) || c.default_vnd_per_kg,
                    }))
                  }
                  className="font-mono-num w-28 px-2.5 py-1 rounded-md border text-right text-xs"
                  style={{
                    background: "var(--studio-surface)",
                    borderColor: "var(--studio-border-strong)",
                    color: "var(--studio-ink)",
                  }}
                />
              </div>
            ))}
            <div className="pt-2">
              <StudioButton
                variant="secondary"
                size="sm"
                className="w-full"
                onClick={() => onSavePrices(draftPrices)}
              >
                <Save className="w-3.5 h-3.5" />
                {t.savePrices}
              </StudioButton>
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
