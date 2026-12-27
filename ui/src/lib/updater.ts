import type { ActionOutcomeDto, UpdateInfoDto, UpdateProgress, UpdateResult } from './types.ts';

interface UpdateHost {
  result(): Promise<UpdateResult | null>;
  check(): Promise<UpdateInfoDto>;
  stage(version: string, onProgress: (event: UpdateProgress) => void): Promise<ActionOutcomeDto>;
  restart(version: string): Promise<ActionOutcomeDto>;
}

export interface UpdateState {
  info: UpdateInfoDto | null;
  busy: 'check' | 'download' | 'restart' | null;
  progress: UpdateProgress | null;
  ready: boolean;
  deferred: boolean;
  error: string | null;
  previous: UpdateResult | null;
  resultError: string | null;
}

// Presentation guard only. Native code independently selects and verifies the release.
export function canDownload(info: UpdateInfoDto | null): boolean {
  return !!info?.has_update && info.supported === true && !!info.download_url &&
    !!info.latest_version && info.asset_name === 'invora-print-studio.exe' &&
    Number.isSafeInteger(info.asset_size) && (info.asset_size ?? 0) > 0 && /^[a-f0-9]{64}$/i.test(info.sha256 ?? '');
}

function describe(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

/** One session per mounted workspace. Operations lock synchronously, even before React repaints. */
export function createUpdater(host: UpdateHost) {
  let state: UpdateState = {
    info: null, busy: null, ready: false, deferred: false, progress: null,
    error: null, previous: null, resultError: null,
  };
  const listeners = new Set<() => void>();
  const publish = (patch: Partial<UpdateState>) => {
    state = { ...state, ...patch };
    listeners.forEach(notify => notify());
  };
  let initialized = false;
  const check = async () => {
    if (state.busy || state.ready) return;
    publish({ busy: 'check', error: null });
    try {
      const info = await host.check();
      publish({ info, busy: null });
    } catch (error) {
      publish({ info: null, busy: null, error: describe(error) });
    }
  };
  return {
    subscribe(notify: () => void) {
      listeners.add(notify);
      return () => { listeners.delete(notify); };
    },
    snapshot: () => state,
    async initialize() {
      if (initialized) return;
      initialized = true;
      // Also acknowledges the new window to the old process. Never wait for the network first.
      const result = host.result().then(previous => publish({ previous }))
        .catch(error => publish({ resultError: describe(error) }));
      await Promise.all([result, check()]);
    },
    check,
    async download() {
      const info = state.info;
      if (state.busy || state.ready || !info || !canDownload(info)) return;
      publish({ busy: 'download', progress: null, error: null, previous: null });
      let listening = true;
      try {
        const outcome = await host.stage(info.latest_version, event => {
          // A channel can flush just after the command settles. Only its return value authorizes restart.
          if (listening && event.phase !== 'ready') publish({ progress: event });
        });
        if (!outcome.ok) throw new Error(outcome.message);
        publish({ busy: null, ready: true, progress: null, deferred: false });
      } catch (error) {
        publish({ busy: null, error: describe(error), progress: null });
      } finally {
        listening = false;
      }
    },
    later() {
      if (state.ready && !state.busy) publish({ deferred: true });
    },
    async restart() {
      if (state.busy || !state.ready || !state.info) return;
      const expected = state.info.latest_version;
      publish({ busy: 'restart', deferred: false });
      try {
        const outcome = await host.restart(expected);
        if (!outcome.ok) throw new Error(outcome.message);
        // Keep locked: only the restarted app can confirm a completed upgrade.
      } catch (error) {
        publish({ busy: null, ready: false, error: describe(error) });
      }
    },
  };
}

export type Updater = ReturnType<typeof createUpdater>;
