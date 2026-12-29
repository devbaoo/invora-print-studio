import type { CutSpecDto, MultiSplitResponseDto, ViewportTool, WorkflowTab } from './types.ts';

export function leavesDraft(active: boolean, tool: ViewportTool, next: ViewportTool | WorkflowTab | 'open') {
  return active && next !== tool && next !== 'split';
}

/** Check the same revision after every await, including native Save As. */
export function createSplitSession() {
  let revision = 0;
  const current = () => {
    const ticket = revision;
    return () => ticket === revision;
  };
  return {
    start() { revision++; return current(); },
    current,
    invalidate() { revision++; },
  };
}

export function openInitialDocument(loads: ReturnType<typeof createSplitSession>, onOpen: (path: string) => void) {
  let started = false;
  return async (readPath: () => Promise<string | null>) => {
    if (started) return;
    started = true;
    const current = loads.current();
    const path = await readPath();
    if (path && current()) onOpen(path);
  };
}

type Basis = {result_id:number; plate_index?:number; smooth:boolean; req:{printer:string; material:string; nozzle:string; archetype_override:string|null}};
export function matchesBasis(a: Basis, b: Basis) {
  return a.result_id === b.result_id && a.plate_index === b.plate_index && a.smooth === b.smooth && a.req.material === b.req.material &&
    a.req.printer === b.req.printer && a.req.nozzle === b.req.nozzle && a.req.archetype_override === b.req.archetype_override;
}

/** Both per-cut selection and shared fit changes retire the old preview before publication. */
export function editFit<T>(previous: T, update: (value:T) => T, invalidate: () => void) {
  const next = update(previous);
  invalidate();
  return next;
}

export function cutMode(cuts: CutSpecDto[]) {
  const enabled = cuts.filter(c => c.enabled);
  if (!enabled.length) return 'empty';
  if (!enabled.some(c => c.stroke_kind === 'seam')) return 'legacy';
  // A local pick can isolate one jointed loop. Full planes and patches cannot guarantee that.
  return enabled.every(c => c.stroke_kind === 'seam' || (
    c.stroke_kind == null && !c.closed_contour && !c.stroke?.length && !c.stroke_normals?.length &&
    c.radius_mm != null && Number.isFinite(c.radius_mm) && c.radius_mm > 0 &&
    !c.allow_unjointed && c.joint !== 'dovetail'
  )) ? 'surface' : 'mixed';
}

export type StrokeIntent = 'complete' | 'exact' | 'auto' | 'legacy';

export function strokeIntent(cuts: CutSpecDto[], seamTool: boolean, closed: boolean | null): StrokeIntent {
  if (seamTool) return closed ? 'exact' : 'complete';
  const mode = cutMode(cuts);
  if (closed || mode === 'legacy' || mode === 'mixed') return 'legacy';
  return mode === 'empty' && closed === null ? 'auto' : 'complete';
}

/** An open drag completes itself from 3 points. A deliberate closed loop keeps its 4-point minimum. */
export function minDraftPoints(intent: StrokeIntent) {
  return intent === 'exact' || intent === 'legacy' ? 4 : 3;
}

export function strokeGeometry(spec: CutSpecDto, points: CutSpecDto['stroke'], normals: CutSpecDto['stroke_normals']) {
  // The fitted ring has its own sampling and no longer corresponds to brush normals.
  return spec.stroke_kind === 'seam'
    ? { stroke: spec.stroke, stroke_normals: undefined, closed_contour: true }
    : { stroke: points, stroke_normals: normals, closed_contour: spec.closed_contour };
}

/** The bridge owns geometric checks. Never authorize an incomplete preview client-side. */
export function canExport(result: MultiSplitResponseDto | null, seamCount: number) {
  if (!result || !Number.isSafeInteger(result.result_id) || result.result_id <= 0) return false;
  if (!seamCount) {
    const square = result.reports.some(r => r.joints.some(j => j.kind === 'square' || j.kind === 'square_auto'));
    return !square || (result.all_watertight && result.reports.every(r => r.watertight_a && r.watertight_b && r.min_wall_ok));
  }
  const ids = new Set(result.preview_parts.map(p => p.part_index));
  const order = result.assembly_order;
  if (!result.all_watertight || result.part_count !== seamCount + 1 || ids.size !== result.part_count ||
    !ids.has(0) || result.reports.length !== seamCount || order?.length !== seamCount) return false;
  const edges = new Set<string>();
  for (const r of result.reports) {
    if (!pairOwners([...ids],r) || !r.watertight_a || !r.watertight_b || !r.min_wall_ok ||
      !(r.interlock_depth_mm > 0) || !r.joints.length || r.joints.some(j => !(j.radius_mm > 0 && j.depth_mm > 0))) return false;
    const key = [r.socket_part,r.peg_part].sort().join(':');
    if (edges.has(key)) return false;
    edges.add(key);
  }
  const placed = new Set([0]);
  for (const id of order) {
    if (placed.has(id) || !ids.has(id) || !result.reports.some(r =>
      (r.peg_part === id && placed.has(r.socket_part!)) || (r.socket_part === id && placed.has(r.peg_part!)))) return false;
    placed.add(id);
  }
  return true;
}

type Owners = { socket_part?:number; peg_part?:number };
function pairOwners(ids: number[], pair: Owners) {
  const { socket_part:socket, peg_part:peg } = pair;
  return socket != null && peg != null && socket !== peg && ids.includes(socket) && ids.includes(peg)
    ? { socket, peg } : null;
}

export function inspectPair(ids: number[], pair: Owners) {
  const owners = pairOwners(ids,pair);
  return owners ? ids.filter(i => i !== owners.socket && i !== owners.peg) : null;
}

/** The job must still describe the current export geometry as well as the latest request. */
export async function readLayout<T extends {result_id:number; plate_index?:number}>(
  session: ReturnType<typeof createSplitSession>, layout: {result_id:number; plate_index?:number}, fetch:()=>Promise<T>,
) {
  const current = session.start();
  try {
    const result = await fetch();
    return current() && result.result_id === layout.result_id && result.plate_index === layout.plate_index ? result : null;
  } catch (err) {
    if (current()) throw err;
    return null;
  }
}

// Object spread retains this through immutable history edits. JSON IPC never sees it.
const source = Symbol('initial stroke');
type EditableCut = CutSpecDto & { [source]?: CutSpecDto['stroke'] };
export function withSourceStroke(cut: CutSpecDto): EditableCut {
  return cut.stroke_kind === 'seam' ? {...cut, [source]:cut.stroke} : cut;
}
export function sourceStroke(cut?: EditableCut) { return cut?.[source]; }

export function toggleHidden(ids: number[], index: number, isolated?: number | null) {
  const hidden = ids.includes(index) || (isolated != null && index !== isolated);
  return hidden ? ids.filter(i => i !== index) : [...ids, index];
}
