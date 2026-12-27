import React from "react";
import { CheckCircle2, AlertTriangle, FolderOpen, Wrench, Cpu, Box, Download, RefreshCw } from "lucide-react";
import type { EnvironmentDto, Lang } from "../lib/types";
import { canDownload, type Updater, type UpdateState } from '../lib/updater';
import { openUpdatePage } from '../lib/api';
import { COPY } from "../lib/i18n";
import { StatusBadge, StudioButton } from "../components/StudioPrimitives";

const RELEASE_PAGE = 'https://github.com/devbaoo/invora-print-studio/releases/latest';

interface InstallTabProps {
  env: EnvironmentDto | null;
  lang: Lang;
  onRevealPath: (path: string) => void;
  updater: Updater;
  updateState: UpdateState;
  restartBlocked?: boolean;
  desktop?: boolean;
}

export const InstallTab: React.FC<InstallTabProps> = ({
  env,
  lang,
  onRevealPath,
  updater,
  updateState,
  restartBlocked = false,
  desktop = true,
}) => {
  const t = COPY[lang].install;
  const { info:update, busy, ready, progress, previous, error, resultError, deferred } = updateState;
  const [manualStatus, setManualStatus] = React.useState<'copied'|'copyHint'|null>(null);
  const manual = async (copy: boolean) => {
    try {
      if (copy) await navigator.clipboard.writeText(RELEASE_PAGE);
      else await openUpdatePage();
      setManualStatus(copy ? 'copied' : null);
    } catch {
      setManualStatus('copyHint');
    }
  };
  const checking = busy === 'check';
  const unsupported = !desktop || update?.supported === false;
  const showManual = !busy && !ready && (unsupported || !!error || !!resultError || previous?.ok === false || update?.has_update);
  const current = update?.current_version ?? env?.app_version;
  const executable = update?.exe_path ?? env?.exe_path;
  const log = previous?.log_path || update?.log_path || env?.log_path;
  const verified = canDownload(update);
  const downloading = progress?.phase === 'downloading';
  const total = progress?.total;
  const received = Math.max(0,progress?.downloaded ?? 0);
  const percent = total && total > 0 ? Math.min(100, Math.floor(100 * received / total)) : undefined;
  const size = (bytes:number) => `${(bytes / 1048576).toLocaleString(lang,{maximumFractionDigits:2})} MiB`;
  const stage = progress?.phase === 'preparing' ? t.preparing : progress?.phase === 'verifying' ? t.verifying :
    downloading ? t.updating : t.checkingAsset;

  return (
    <div className="space-y-4">
      {/* App update */}
      <div
        className="p-4 rounded-xl border space-y-3"
        style={{
          background: "var(--studio-well)",
          borderColor: update?.has_update ? "rgba(245, 158, 11, 0.55)" : "var(--studio-border)",
        }}
      >
        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5">
          <div className="flex items-center gap-2 font-semibold text-[13px]">
            <Download className="w-4 h-4" style={{ color: "var(--studio-accent)" }} />
            <span>{t.updateTitle}</span>
          </div>
          {update && !ready && !checking && (
            <StatusBadge tone={update.has_update ? "warn" : "ok"}>
              {update.has_update ? t.updateAvailable : t.upToDate}
            </StatusBadge>
          )}
        </div>

        <dl className="space-y-1.5 text-xs" style={{ color:'var(--studio-ink-secondary)' }}>
          {current && <div className="flex justify-between gap-3"><dt>{t.current}</dt><dd className="font-mono-num">v{current}</dd></div>}
          {update && <div className="flex justify-between gap-3"><dt>{t.latest}</dt><dd className="font-mono-num">v{update.latest_version}</dd></div>}
        </dl>
        {previous && <div role={previous.ok ? 'status' : 'alert'} className="text-xs space-y-1 break-words"
          style={{color:previous.ok ? 'var(--studio-ok)' : 'var(--studio-err)'}}>
          <strong>{previous.ok ? t.previousOk : t.previousFailed} · v{previous.version}</strong>
          <p>{previous.message}</p>
        </div>}
        {resultError && <p role="alert" className="text-xs break-words" style={{color:'var(--studio-warn)'}}>{t.resultFailed}: {resultError}</p>}

        {update?.has_update && update.release_notes && (
          <div className="space-y-1">
            <div className="text-[11.5px] font-medium" style={{ color: "var(--studio-ink-muted)" }}>
              {t.releaseNotes}
            </div>
            <p
              className="text-[11.5px] leading-relaxed whitespace-pre-line max-h-28 overflow-y-auto studio-scroll"
              style={{ color: "var(--studio-ink-secondary)" }}
            >
              {update.release_notes}
            </p>
          </div>
        )}

        {busy === 'download' && <div className="space-y-1 text-xs">
          <div role="status" className="flex justify-between font-semibold gap-2">
            <span>{stage}</span>{downloading && percent != null && <span className="tabular-nums">{percent}%</span>}
          </div>
          <progress aria-label={stage} className="w-full h-2.5" max={100} value={downloading ? percent : undefined}
            style={{accentColor:'var(--studio-accent)'}}/>
          {downloading && <div className="tabular-nums">{size(received)}{total ? ` / ${size(total)}` : ''}</div>}
        </div>}
        {busy === 'restart' ? <p role="status" className="flex gap-2 items-center text-sm"><RefreshCw size={15} className="animate-spin"/>{t.restarting}</p> :
          ready && <div role="status" className="text-xs space-y-1.5">
            <strong className="flex items-center gap-1.5" style={{color:'var(--studio-ok)'}}><CheckCircle2 size={15}/>{t.ready}</strong>
            <p>{t.saveFirst}</p>
            {deferred && <p>{t.deferred}</p>}
            {restartBlocked && <p style={{color:'var(--studio-warn)'}}>{t.busyHint}</p>}
          </div>}
        {unsupported ? <p className="text-xs">{t.unsupported}</p> : update?.has_update && !verified &&
          <p className="text-xs" style={{color:'var(--studio-warn)'}}>{update.download_url ? t.unverifiable : t.noInstaller}</p>}
        {desktop && error && <div role="alert" className="text-xs break-words space-y-1">
          <strong style={{color:'var(--studio-err)'}}>{update ? t.failed : t.checkFailed}</strong>
          <p>{error}</p>{update && <p>{t.retryHint}</p>}
        </div>}
        {desktop && <div className="flex flex-wrap gap-2">
          {ready ? <>
            <StudioButton size="sm" variant="primary" disabled={!!busy || restartBlocked} onClick={() => void updater.restart()}>
              {t.restartUpdate}
            </StudioButton>
            {!deferred && !busy && <StudioButton size="sm" onClick={updater.later}>{t.later}</StudioButton>}
          </> : <>
            {verified && <StudioButton size="sm" variant="primary" disabled={!!busy} onClick={() => void updater.download()}>
              <Download className="w-3.5 h-3.5" />{t.downloadUpdate}
            </StudioButton>}
            <StudioButton size="sm" variant="secondary" disabled={!!busy} onClick={() => void updater.check()}>
              <RefreshCw className={`w-3.5 h-3.5 ${checking ? 'animate-spin' : ''}`} />
              {checking ? t.checking : t.checkUpdates}
            </StudioButton>
          </>}
        </div>}
        {showManual && <div className="space-y-1.5 text-xs">
          <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
            {desktop && <button type="button" className="studio-btn py-1 font-semibold underline underline-offset-4"
              style={{color:'var(--studio-accent-ink)'}} onClick={() => void manual(false)}>{t.manual}</button>}
            <button type="button" className="studio-btn py-1 underline underline-offset-4" onClick={() => void manual(true)}>{t.copyLink}</button>
          </div>
          {manualStatus && <p role="status">{t[manualStatus]}</p>}
          <p className="break-all select-all" style={{color:'var(--studio-ink-secondary)'}}>{RELEASE_PAGE}</p>
          <p>{t.manualHint}</p>
        </div>}
        {(executable || log) && <dl className="pt-2 border-t text-xs space-y-1.5" style={{borderColor:'var(--studio-border-strong)',color:'var(--studio-ink-secondary)'}}>
          {executable && <div><dt className="font-semibold">{t.executable}</dt><dd className="break-all select-text">{executable}</dd></div>}
          {log && <div><dt className="font-semibold">{t.log}</dt><dd className="break-all select-text">{log}</dd></div>}
        </dl>}
      </div>

      {env && <>
      {/* Creality Print 7.3 */}
      <div
        className="p-4 rounded-xl border space-y-3"
        style={{ background: "var(--studio-well)", borderColor: "var(--studio-border)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5">
          <div className="flex items-center gap-2 font-semibold text-[13px]">
            <Wrench className="w-4 h-4" style={{ color: "var(--studio-accent)" }} />
            <span>{t.crealityTitle}</span>
          </div>
          <StatusBadge tone={env.creality.installed ? "ok" : "warn"}>
            {env.creality.installed ? (
              <CheckCircle2 className="w-3 h-3" />
            ) : (
              <AlertTriangle className="w-3 h-3" />
            )}
            {env.creality.installed ? `${t.detected} (${env.creality.version_label})` : t.notFound}
          </StatusBadge>
        </div>

        <div className="space-y-1.5 text-xs" style={{ color: "var(--studio-ink-secondary)" }}>
          <div className="flex justify-between gap-3">
            <span style={{ color: "var(--studio-ink-muted)" }}>{t.presetVer}</span>
            <span className="font-mono-num">{env.creality.preset_version}</span>
          </div>
          <div className="flex justify-between gap-3">
            <span style={{ color: "var(--studio-ink-muted)" }}>{t.userDirs}</span>
            <span className="font-mono-num">{env.creality.user_dirs.length}</span>
          </div>
        </div>

        {env.creality.ver_dir && (
          <StudioButton size="sm" variant="secondary" onClick={() => onRevealPath(env.creality.ver_dir!)}>
            <FolderOpen className="w-3.5 h-3.5" />
            {t.openFolder}
          </StudioButton>
        )}

        <p className="text-[11.5px] leading-relaxed" style={{ color: "var(--studio-ink-muted)" }}>
          {t.restartNote}
        </p>
      </div>

      {/* SolidCraft */}
      <div
        className="p-4 rounded-xl border space-y-2"
        style={{ borderColor: "var(--studio-border)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5">
          <div className="flex items-center gap-2 font-semibold text-[13px]">
            <Box className="w-4 h-4" style={{ color: "var(--studio-ink-secondary)" }} />
            <span>{t.solidcraftTitle}</span>
          </div>
          <StatusBadge tone={env.solidcraft_path ? "ok" : "neutral"}>
            {env.solidcraft_path ? t.detected : t.notFound}
          </StatusBadge>
        </div>
        {env.solidcraft_path && (
          <div className="font-mono-num text-[11px] break-all" style={{ color: "var(--studio-ink-muted)" }}>
            {env.solidcraft_path}
          </div>
        )}
      </div>

      {/* Slicer CLI */}
      <div
        className="p-4 rounded-xl border space-y-2"
        style={{ borderColor: "var(--studio-border)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5">
          <div className="flex items-center gap-2 font-semibold text-[13px]">
            <Cpu className="w-4 h-4" style={{ color: "var(--studio-ink-secondary)" }} />
            <span>{t.slicerTitle}</span>
          </div>
          <StatusBadge tone={env.slicer_name ? "ok" : "neutral"}>
            {env.slicer_name ?? t.geometricFallback}
          </StatusBadge>
        </div>
        {env.slicer_path && (
          <div className="font-mono-num text-[11px] break-all" style={{ color: "var(--studio-ink-muted)" }}>
            {env.slicer_path}
          </div>
        )}
      </div>
      </>}
    </div>
  );
};
