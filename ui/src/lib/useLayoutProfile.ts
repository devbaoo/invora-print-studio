import { useCallback, useEffect, useRef, useState } from 'react';
import { analyzeSplit, generatePreset } from './api';
import { createSplitSession, matchesBasis, readLayout } from './splitSession';
import { requiredMargin } from './plateLayout';
import type { PowerSettings, PresetRequest, SplitAnalysisDto } from './types';

type Settings = { result_id:number; plate_index:number; req:PresetRequest; power:PowerSettings; smooth:boolean };
type Layout = { input:Settings; data?:SplitAnalysisDto; error?:string };

/** Keep the source analysis and layout analysis independent, including in-flight edits. */
export function useLayoutProfile() {
  const [session] = useState(createSplitSession);
  const [input, setInput] = useState<Settings | null>(null);
  const [output, setOutput] = useState<Layout | null>(null);
  const [active, setActive] = useState(false);
  const cached = useRef<Layout | null>(null);
  const clear = useCallback(() => {
    session.invalidate();
    cached.current = null;
    setInput(null);
    setOutput(null);
    setActive(false);
  }, [session]);
  const select = (next:Settings) => {
    setActive(true);
    if (input && input.result_id === next.result_id && input.plate_index === next.plate_index && input.smooth === next.smooth) return;
    session.invalidate();
    cached.current = null;
    setInput(next);
  };
  const update = (patch:Partial<Pick<Settings,'req'|'power'>>) => {
    session.invalidate();
    setInput(prev => prev ? {...prev,...patch} : null);
  };
  useEffect(() => {
    if (!input) return;
    // Coalesce rapid price/power slider changes. Never present the previous totals during refresh.
    const timer = window.setTimeout(async () => {
      try {
        const previous = cached.current;
        const data = await readLayout(session, input, async () => {
          const { req, power, result_id, smooth, plate_index } = input;
          if (!previous?.data || !matchesBasis(previous.input, input)) {
            cached.current = null;
            return analyzeSplit(result_id, req, power, smooth, plate_index);
          }
          const [bundle, cost] = await generatePreset(req,power,result_id,plate_index);
          return {...previous.data, bundle, cost, required_margin_mm:requiredMargin(req,bundle.effective,bundle.preset)};
        });
        if (data) {
          cached.current = {input, data};
          setOutput(cached.current);
        }
      } catch (err) {
        setOutput({input, error:err instanceof Error ? err.message : String(err)});
      }
    }, 100);
    return () => { window.clearTimeout(timer); session.invalidate(); };
  }, [input, session]);
  const current = input && output?.input === input ? output : null;
  return { input, active:active && input !== null, select, update, clear, useSource:() => setActive(false),
    current:session.current,
    data:current?.data, error:current?.error, busy:input !== null && !current };
}
