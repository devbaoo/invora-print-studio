import { Layers, RotateCcw } from 'lucide-react';
import { COPY, formatVnd } from '../lib/i18n';
import type { Lang, SplitAnalysisDto } from '../lib/types';
import { SegmentedControl } from './StudioPrimitives';

interface Props {
  lang: Lang;
  active: boolean;
  plateLabel?: string;
  data?: SplitAnalysisDto;
  busy: boolean;
  error?: string;
  onRetry: () => void;
  onSelect: (layout: boolean) => void;
}

export function PrintBasis({lang,active,data,busy,error,onRetry,onSelect,plateLabel}:Props) {
  const t = COPY[lang].preset;
  const fmt = (n:number) => n.toLocaleString(lang, { maximumFractionDigits:2 });
  return <section aria-label={t.basis} className="pb-3 mb-4 border-b space-y-2.5 text-[13px]" style={{borderColor:'var(--studio-border)'}}>
    <SegmentedControl options={[{value:'original',label:t.original},{value:'split',label:plateLabel ?? t.layout}]}
      value={active ? 'split' : 'original'} onChange={v => onSelect(v === 'split')}/>
    {active && (busy ? <p role="status">{t.estimating}</p> : error ? <div role="alert" style={{color:'var(--studio-err)'}}>
      <p>{error}</p><button type="button" className="studio-btn flex items-center gap-1 mt-1 p-1" onClick={onRetry}><RotateCcw size={14}/>{t.retry}</button>
    </div> : data && <>
      <div className="flex gap-2 items-center font-semibold"><Layers size={16} style={{color:'var(--studio-accent)'}}/>
        {data.arranged ? t.arrange : t.pose} · {data.mesh_summary.part_count} {t.parts} · {data.joint_count} {COPY[lang].split.jointsPlaced}
      </div>
      <div className="flex justify-between gap-2 tabular-nums"><span>{data.mesh_summary.bbox_mm.map(fmt).join(' × ')} mm</span>
        <strong>{formatVnd(data.cost.total_vnd)}</strong>
      </div>
      <p className="text-xs" style={{color:'var(--studio-ink-secondary)'}}>{data.arranged && !plateLabel && `${t.displayPose} `}{t.estimate}</p>
      <details>
        <summary className="cursor-pointer font-semibold">{t.contact}</summary>
        <dl className="space-y-1 pt-2 tabular-nums">
          {([[t.area,data.analysis.bed_contact_mm2,'mm²'],[t.minWall,data.min_wall_mm,'mm'],[t.engagement,data.min_engagement_mm,'mm'],[t.diameter,data.min_peg_diameter_mm,'mm']] as const)
            .map(([label,n,unit]) => n != null && Number.isFinite(n) ? <div key={label} className="flex justify-between gap-3">
              <dt>{label}</dt><dd className="font-medium whitespace-nowrap">{fmt(n)} {unit}</dd>
            </div> : null)}
        </dl>
        {!!data.analysis.bed_contact_by_body_mm2?.length && <p className="text-xs mt-1" style={{color:'var(--studio-ink-secondary)'}}>
          {t.partDetails}: {data.analysis.bed_contact_by_body_mm2.map(fmt).join(' · ')} mm²
        </p>}
        <p className="text-xs mt-1" style={{color:'var(--studio-ink-secondary)'}}>{t.sampling}</p>
      </details>
    </>)}
  </section>;
}
