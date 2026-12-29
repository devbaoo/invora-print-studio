import { ArrowLeft, Box, ChartColumn, ChevronDown, ChevronLeft, ChevronRight, Download, ExternalLink, Eye, Focus, HardDriveDownload, RotateCcw, Scan } from 'lucide-react';
import { visibleJoint } from '../lib/studioGeometry';
import { COPY, formatVnd } from '../lib/i18n';
import { partName, splitCopy, splitNumber } from '../lib/splitCopy';
import type { Lang, MultiSplitResponseDto, SplitReportDto } from '../lib/types';
import { ToggleSwitch } from '../components/StudioPrimitives';
import type { PlateControls, SplitTabProps } from './SplitTab';
import { IconButton, Visibility } from './splitControls';

export function SplitReview(p: SplitTabProps & { result: MultiSplitResponseDto }) {
  const { result, lang, explodeMm, resultIsSurface: surface, selectedPartId, isolatedPart } = p;
  const { preview_parts: parts, reports, plates = [] } = result;
  const ui = plates.length ? p.plateUI : undefined;
  const bed = ui?.bed ? plates[ui.index] : undefined;
  const poses = new Map(bed?.placements.map(pose => [pose.part_index, pose]));
  const shown = bed ? parts.filter(part => poses.has(part.part_index)) : parts;
  const t = splitCopy(lang);
  const s = COPY[lang].split;
  const names = new Map(parts.map(({part_index: id, name}) => [id, surface ? partName(name, lang) : name]));
  const ids = [...names.keys()];
  const visible = ids.filter(id => !p.hiddenPartIds.includes(id) && (isolatedPart === null || id === isolatedPart));
  const focus = p.focusedReportIndex ?? null;
  // Keep the reveal action available even when one side is hidden or isolated.
  const report = surface ? visibleJoint(reports, visible, selectedPartId, focus)
    ?? visibleJoint(reports, ids, selectedPartId, focus) : undefined;
  const reportIndex = report ? reports.indexOf(report) : -1;
  const joints = reports.reduce((n, r) => n + r.joints.length, 0);
  const square = (kind: string) => kind === 'square' || kind === 'square_auto';
  const hasSquare = reports.some(r => r.joints.some(j => square(j.kind)));
  const warnings = [...new Set([...result.warnings, ...reports.flatMap(r => r.warnings)])];
  const blocked = p.splitting || !p.canExport || ui?.unsafe;
  return <>
    <div className="si-scroll">
      <section>
        <div className="si-segments">
          <button aria-pressed={!bed && explodeMm === 0} onClick={() => p.onExplodeChange(0)}>{t.assembled}</button>
          <button aria-pressed={!bed && explodeMm > 0} onClick={() => p.onExplodeChange(explodeMm || 18)}>{t.apart}</button>
          {ui && <button aria-pressed={!!bed} onClick={() => ui.onChoose(ui.index)}>{t.bed}</button>}
        </div>
        {ui && <>
          <div className="si-line">
            <div>
              <IconButton label={t.prevPlate} disabled={ui.index === 0 || p.splitting} onClick={() => ui.onChoose(ui.index - 1)}><ChevronLeft /></IconButton>
              <strong aria-live="polite">{t.plate(ui.index + 1, plates.length)}</strong>
              <IconButton label={t.nextPlate} disabled={ui.index === plates.length - 1 || p.splitting} onClick={() => ui.onChoose(ui.index + 1)}><ChevronRight /></IconButton>
            </div>
            <span>{t.parts(plates[ui.index].placements.length)}</span>
          </div>
          <div className="si-line"><strong>{t.quality}</strong>
            <button className="si-button" disabled={p.splitting} onClick={ui.onOptimize}><RotateCcw />{p.splitting ? s.splitting : t.optimize}</button>
          </div>
        </>}
        {!ui && <p>{p.params.arrange_plate ? t.legacyLayout : t.unarranged}</p>}
        {!bed && <label className="si-range">
          <span className="si-line">{t.distance}<strong>{explodeMm} mm</strong></span>
          <input type="range" min={0} max={100} step={1} value={explodeMm} aria-valuetext={`${explodeMm} mm`}
            onChange={e => p.onExplodeChange(e.target.valueAsNumber)} />
        </label>}
      </section>
      {ui && <PlateSummary ui={ui} lang={lang} busy={p.analyzingResult} />}
      <section>
        <div className="si-line">
          <h3>{bed ? `${t.bed} ${ui!.index + 1}` : <>{t.parts(result.part_count)} <small>· {joints} {s.jointsPlaced}</small></>}</h3>
          <IconButton label={t.showAll} onClick={p.onShowAll} disabled={!p.hiddenPartIds.length && isolatedPart === null}><Eye /></IconButton>
        </div>
        <div className="si-list">
          {shown.map(({ part_index: id, color_hex }) => {
            const name = names.get(id)!;
            const pose = poses.get(id);
            const solo = isolatedPart === id;
            const hidden = !visible.includes(id);
            return <div key={id} className="si-row" data-active={id === selectedPartId}>
              <button className="si-item" aria-pressed={id === selectedPartId} onClick={() => p.onSelectPart(id)}>
                <Box style={{ color: color_hex ?? undefined }} /><span>{name}
                  {pose && <small className={`si-reason${pose.caution ? ' si-warning' : ''}`}>
                    {t.reasons[pose.reason]} · {Math.round(pose.score)}/100
                    {pose.caution && <><br />{lang === 'vi' ? 'Kiểm tra khớp, độ bám và support' : 'Check joints, adhesion and supports'}</>}
                    <br />{t.contact} {splitNumber(pose.contact_mm2,lang,1)} mm² · {t.overhang} {splitNumber(pose.overhang_mm2,lang,1)} mm²
                  </small>}
                </span>
              </button>
              <IconButton label={solo ? t.exitSolo : `${t.isolate} ${name}`} aria-pressed={solo} onClick={() => p.onIsolatePart(solo ? null : id)}><Focus /></IconButton>
              <Visibility lang={lang} name={name} hidden={hidden} toggle={() => p.onTogglePartVisibility(id)} />
            </div>;
          })}
        </div>
        {bed && <p className={bed.placements.some(p => p.caution) ? 'si-warning' : ''}>
          {bed.placements.some(p => p.reason === 'neck') ? t.neckSupport : t.checkSupport}
        </p>}
      </section>
      <section>
        {!bed && <>
        <div className="si-line">
          <h3>{t.joint}</h3>
          {surface && reports.length > 1 && <select className="si-connector" aria-label={t.joint} value={reportIndex}
            onChange={e => p.onFocusJoint(Number(e.target.value))}>
            {!report && <option value={-1} disabled>{t.choosePair}</option>}
            {reports.map((_, index) => {
              const r = visibleJoint(reports, ids, null, index);
              if (!r) return null;
              return <option key={index} value={index}>{index + 1}. {names.get(r.peg_part)} ↔ {names.get(r.socket_part)}</option>;
            })}
          </select>}
        </div>
        {report && <>
          <div className="si-line">
            <strong>{t.peg}: {names.get(report.peg_part)}</strong><span>{t.socket}: {names.get(report.socket_part)}</span>
          </div>
          {report.joints.filter(j => !square(j.kind)).map(j => <p key={j.id}>
            {j.kind === 'KeyedPeg' || j.kind === 'keyed' ? s.keyed : j.kind === 'TaperedPeg' || j.kind === 'tapered' ? s.tapered : j.kind}
            {` · R ${splitNumber(j.radius_mm, lang)} mm`}
            <br />
            {`${t.pegLength} ${splitNumber(report.interlock_depth_mm, lang)} mm · ${t.socketDepth} ${splitNumber(j.depth_mm, lang)} mm`}
          </p>)}
        </>}
        {(report ? [report] : reports).map((r, index) => r.joints.filter(j => square(j.kind)).map(j =>
          <p key={`${index}:${j.id}`}>
            {s.square} · {j.kind === 'square_auto' ? t.autoFit : t.manualFit} · {t.width} {splitNumber(2 * j.radius_mm, lang)} mm<br />
            {t.radial} {splitNumber(j.clearance_per_side_mm ?? r.measured_radial_clear_mm, lang, 3)} mm · {t.axial} {splitNumber(r.measured_axial_clear_mm, lang)} mm<br />
            {t.pegLength} {splitNumber(surface ? r.interlock_depth_mm : j.depth_mm, lang)} mm · {t.socketDepth} {splitNumber(surface ? j.depth_mm : j.depth_mm + r.measured_axial_clear_mm, lang)} mm
          </p>))}
        {report && <button className="si-button" onClick={() => p.onFocusJoint(reportIndex)}><Scan />{t.pair}</button>}
        {(report || hasSquare) && <p>{t.fitNote}</p>}
        {surface && p.canExport && !!result.assembly_order?.length && <div>
          <strong>{t.order}</strong>
          <p>{result.assembly_order.map((id, i) => `${i + 1}. ${names.get(id)}`).join(' · ')}</p>
        </div>}
        {joints > 0 && <ToggleSwitch label={t.markers} checked={p.showJoints} onChange={p.onShowJoints} />}
        {reports.length > 0 && <details>
          <summary>{report ? t.measured : s.verifyTitle}<ChevronDown /></summary>
          <Measurements reports={report ? [report] : reports} lang={lang} />
        </details>}
        </>}
        <p className={result.all_watertight ? '' : 'si-warning'}>{result.all_watertight ? s.allWatertight : t.openMesh}</p>
        {warnings.map(w => <p key={w} className="si-warning">{w}</p>)}
        {ui && <button className="si-button" disabled={blocked} onClick={p.onOpenSolidcraft}><ExternalLink />{s.openSolidcraft}</button>}
        {!surface && !hasSquare && <ToggleSwitch label={s.exportSmooth} checked={p.exportSmooth} onChange={p.onChangeExportSmooth} />}
      </section>
      {!!p.exportedPaths?.length && <details open>
        <summary>{lang === 'vi' ? 'Tệp đã lưu' : 'Saved files'} ({p.exportedPaths.length})<ChevronDown /></summary>
        {p.exportedPaths.map(path => <p key={path}>{path}</p>)}
      </details>}
    </div>
    <footer>
      {ui?.unsafe && <p role="alert">{t.clearance}</p>}
      {!p.canExport && !p.splitting && <p role="alert">{t.blocked}</p>}
      {ui && plates.length > 1 && <p>{t.currentOnly(ui.index + 1)}</p>}
      <div className="si-actions si-review-actions">
        <button className="si-button" onClick={() => p.onToggleSplitView(false)}><ArrowLeft />{t.back}</button>
        <button className="si-button" onClick={p.onAnalyzeResult} disabled={!p.canExport || (!ui && p.analyzingResult)}
          aria-busy={!ui && p.analyzingResult} title={t.analyzeHint}>
          <ChartColumn />{ui ? t.editPreset : p.analyzingResult ? t.analyzing : t.analyze}
        </button>
      </div>
      <div className="si-actions">
        {ui ? <button className="si-button" disabled={blocked || !ui.ready} onClick={ui.onWrite}>
          <HardDriveDownload />{ui.installed ? t.install : t.saveJson}
        </button> : <button className="si-button" disabled={blocked} onClick={p.onOpenSolidcraft}><ExternalLink />{s.openSolidcraft}</button>}
        <button className="si-button si-primary" disabled={blocked} onClick={p.onExport3mf}><Download />{plates.length > 1 ? t.files(plates.length) : s.export3mf}</button>
      </div>
    </footer>
  </>;
}

function PlateSummary({ui,lang,busy}:{ui:PlateControls;lang:Lang;busy:boolean}) {
  const t = splitCopy(lang);
  const {data,req} = ui;
  const eff = data?.bundle.effective;
  return <section className="si-plate-summary" aria-live="polite" aria-busy={busy}>
    <div className="si-line"><strong>{ui.material ?? req.material} · {Number(req.nozzle).toLocaleString(lang)} mm</strong>
      <span>{t.estimate}</span>
    </div>
    <p>{t.singleMaterial}</p>
    {busy ? <p role="status">{t.analyzing}</p> : ui.error ? <p role="alert">{ui.error}</p> : data && eff && <>
      <p>{eff.preset_name}</p>
      <div className="si-line"><span>{eff.layer_height_mm} mm · {eff.wall_loops} {lang === 'vi' ? 'vách' : 'walls'} · {eff.infill_density_pct}%</span>
        <span>Brim {eff.brim_type === 'no_brim' ? 0 : eff.brim_width_mm} mm</span></div>
      <div className="si-line"><span>Support</span><span>{eff.support_mode}</span></div>
      <div className="si-line"><span>{splitNumber(data.cost.print_hours,lang,1)} h · {splitNumber(data.cost.filament_g,lang,1)} g</span>
        <strong>{formatVnd(data.cost.total_vnd)}</strong>
      </div>
      {data.bundle.validation?.valid === false && <p role="alert">{t.invalidPreset}</p>}
    </>}
  </section>;
}

function Measurements({ reports, lang }: { reports: SplitReportDto[]; lang: Lang }) {
  const s = COPY[lang].split;
  const joined = reports.filter(r => r.joints.length);
  const square = joined.some(r => r.joints.some(j => j.kind === 'square_auto' || j.kind === 'square'));
  const metrics = [
    [s.mVolErr, Math.max(...reports.map(r => Math.abs(r.volume_error_pct))), 2, '%'],
    [s.mMinWall, Math.min(...joined.map(r => r.min_measured_wall_mm)), 2, 'mm'],
    [s.mCapGap, Math.max(...reports.map(r => r.cap_gap_mm)), 3, 'mm'],
    [s.mInterlock, Math.min(...joined.map(r => r.interlock_depth_mm)), 2, 'mm'],
    [square ? splitCopy(lang).radial : s.mRadial, Math.min(...joined.map(r => r.measured_radial_clear_mm)), square ? 3 : 2, 'mm'],
    [s.mAxial, Math.min(...joined.map(r => r.measured_axial_clear_mm)), 2, 'mm'],
  ] as const;
  return <dl>
    {metrics.map(([label, n, digits, unit]) => <div className="si-line" key={label}>
      <dt>{label}</dt><dd>{Number.isFinite(n) ? `${splitNumber(n, lang, digits)} ${unit}` : '—'}</dd>
    </div>)}
  </dl>;
}
