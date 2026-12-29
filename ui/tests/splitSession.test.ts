import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { CutSpecDto, MultiSplitResponseDto } from '../src/lib/types.ts';
import { editFit, strokeIntent, strokeGeometry, minDraftPoints, createSplitSession, canExport, cutMode, inspectPair, toggleHidden, withSourceStroke, sourceStroke, leavesDraft, openInitialDocument, readLayout, matchesBasis } from '../src/lib/splitSession.ts';

const seam: CutSpecDto = {
  id: 2, label: 'Neck', enabled: true, origin: [0, 0, 0], normal: [0, 0, 1], radius_mm: null,
  stroke_kind: 'seam', joint: 'keyed', closed_contour: true, stroke: [[2,0,0],[0,2,1],[-2,0,0],[0,-2,1]],
  radial_clear: 0.2, axial_clear: 0.25, min_wall: 1.6, chamfer: 0.6,
};
const plane: CutSpecDto = { ...seam, id: 3, stroke_kind: undefined, closed_contour: false, stroke: undefined };
test('single ring and extra waist strokes produce one editable surface seam without legacy overrides', () => {
  for (const existing of [[], Array.from({length:5},(_,id)=>({...seam,id}))]) {
    assert.equal(strokeIntent(existing, false, false), 'complete');
    assert.equal(strokeIntent(existing, true, false), 'complete');
    assert.equal(strokeIntent(existing, true, true), 'exact');
    assert.equal(strokeIntent(existing, false, true), 'legacy');
    const cut = {...seam,...strokeGeometry(seam, [[1,2,3]], [[1,0,0]])};
    assert.equal(cut.closed_contour, true);
    assert.deepEqual(cut.stroke, seam.stroke);
    assert.equal(cut.stroke_normals, undefined);
    assert.equal(cutMode([...existing,cut]), 'surface');
    assert.equal(strokeIntent(existing,false,null),existing.length ? 'complete' : 'auto');
  }
  assert.equal(strokeIntent([plane], false, false), 'legacy');
  assert.deepEqual(strokeGeometry(plane,[[1,2,3]],[[1,0,0]]).stroke, [[1,2,3]]);
});
test('an open drag completes from three points; only a deliberate loop or a legacy cut needs four', () => {
  assert.deepEqual((['complete', 'auto', 'exact', 'legacy'] as const).map(minDraftPoints), [3, 3, 4, 4]);
  assert.equal(minDraftPoints(strokeIntent([], true, false)), 3);
  assert.equal(minDraftPoints(strokeIntent([seam], true, false)), 3);
  assert.equal(minDraftPoints(strokeIntent([seam], false, null)), 3);
  assert.equal(minDraftPoints(strokeIntent([], true, true)), 4, 'a closed loop keeps its 4-point minimum');
  assert.equal(minDraftPoints(strokeIntent([plane], false, null)), 4, 'plane and patch workflows are unchanged');
});

const result = {
  result_id: 7, part_count: 2, all_watertight: true,
  preview_parts: [{part_index: 0}, {part_index: 1}],
  assembly_order: [1],
  reports: [{ socket_part: 0, peg_part: 1, watertight_a: true, watertight_b: true, min_wall_ok: true,
    joints: [{id: 0, depth_mm: 4, radius_mm: 2}], interlock_depth_mm: 4 }],
} as MultiSplitResponseDto;

test('reset keeps the correct source loop across edits and repeated suggestion IDs, out of native payloads', () => {
  const original = withSourceStroke(seam);
  const edited = {...original,stroke:seam.stroke!.slice(1)};
  const other = withSourceStroke({...seam,stroke:edited.stroke});
  assert.deepEqual(sourceStroke(edited), seam.stroke);
  assert.deepEqual(sourceStroke(other), edited.stroke);
  assert.deepEqual(JSON.parse(JSON.stringify(original)), seam);
  assert.equal(sourceStroke(plane), undefined);
});

test('an unfinished brush or surface draft cannot be lost by changing tab, tool or opening another file', () => {
  for (const tool of ['brush','seam'] as const) {
    assert.equal(leavesDraft(true, tool, 'analyze'), true);
    assert.equal(leavesDraft(true, tool, 'open'), true);
    assert.equal(leavesDraft(true, tool, 'orbit'), true);
    assert.equal(leavesDraft(true, tool, tool), false);
    assert.equal(leavesDraft(true, tool, 'split'), false);
    assert.equal(leavesDraft(false, tool, 'analyze'), false);
  }
});

test('Open With ignores an empty path, duplicate mount, or user opening another document first', async () => {
  const opened: string[] = [];
  const onOpen = (path: string) => { opened.push(path); };
  const first = createSplitSession();
  const open = openInitialDocument(first, onOpen);
  await Promise.all([open(async () => 'figure.3mf'),open(async () => 'figure.3mf')]);
  const second = createSplitSession();
  const late = openInitialDocument(second, onOpen)(async () => 'old.stl');
  second.start();
  await late;
  await openInitialDocument(createSplitSession(), onOpen)(async () => null);
  assert.deepEqual(opened,['figure.3mf']);
});

test('only the current split analysis can replace the displayed profile', async () => {
  const gate = createSplitSession();
  const late = readLayout(gate,result,async () => ({result_id:7,cost:20}));
  const next = readLayout(gate,result,async () => ({result_id:7,cost:30}));
  assert.equal(await late,null);
  assert.equal((await next)?.cost,30);
  const stale = readLayout(gate,result,async () => {throw Error('cancelled job');});
  gate.invalidate();
  assert.equal(await stale,null);
  assert.equal(await readLayout(gate,result,async () => ({result_id:8})),null);
});

test('split preset changes invalidate cached geometry only when required', () => {
  const basis={result_id:7,smooth:false,req:{printer:'SPARKX i7',material:'Pla',nozzle:'0.4',archetype_override:null,layer_height:'Auto'}};
  assert.equal(matchesBasis(basis,{...basis,req:{...basis.req,layer_height:'Lh008'}}),true);
  for (const change of [{smooth:true},{result_id:9},{req:{...basis.req,material:'Petg'}},{req:{...basis.req,nozzle:'0.6'}},{req:{...basis.req,archetype_override:'figure'}}]) {
    assert.equal(matchesBasis(basis,{...basis,...change}),false);
  }
});

test('late preview and delayed Save As cannot publish after a new edit or newer job', () => {
  const session = createSplitSession();
  const first = session.start();
  const newer = session.start();
  assert.equal(first(), false);
  assert.equal(newer(), true);
  const saving = session.current();
  session.invalidate();
  assert.equal(newer(), false);
  assert.equal(saving(), false);
});

test('the whole enabled assembly including local picked planes counts for preview and export', () => {
  const local = {...plane, radius_mm:28};
  assert.equal(cutMode([seam,local]), 'surface');
  assert.equal(cutMode([local,seam]), 'surface');
  assert.equal(cutMode([local,{...seam,enabled:false}]), 'legacy');
  for (const patch of [{radius_mm:0},{radius_mm:Infinity},{stroke_kind:'patch' as const},
    {joint:'dovetail' as const},{allow_unjointed:true},{closed_contour:true},{stroke:seam.stroke}]) {
    assert.equal(cutMode([seam,{...local,...patch}]), 'mixed');
  }
});

test('disabled cuts are excluded; never mix surface and legacy operations', () => {
  assert.equal(cutMode([seam, plane]), 'mixed');
  assert.equal(cutMode([seam, {...plane,enabled:false}]), 'surface');
  assert.equal(cutMode([{...seam,enabled:false}, plane]), 'legacy');
  assert.equal(cutMode([]), 'empty');
});

test('a closed mesh without both halves of every joint cannot authorize a seam export', () => {
  assert.equal(canExport(result, 1), true);
  assert.equal(canExport(result, 2), false);
  assert.equal(canExport({...result, result_id: 0}, 1), false);
  assert.equal(canExport({...result, all_watertight:false}, 1), false);
  assert.equal(canExport({...result, preview_parts:result.preview_parts.slice(0,1)}, 1), false);
  for (const patch of [{joints:[]}, {min_wall_ok:false}, {watertight_a:false}, {interlock_depth_mm:0}]) {
    assert.equal(canExport({...result,reports:[{...result.reports[0],...patch}]}, 1), false);
  }
  assert.equal(canExport({...result,reports:[]}, 0), true, 'legacy/color workflows do not require a keyed seam');
});

test('five joints plus waist transfer owner and require a complete, ordered assembly tree', () => {
  const edges = [[6,1],[6,2],[6,3],[0,4],[0,5],[0,6]];
  const full = {...result, part_count:7, assembly_order:[6,1,2,3,4,5],
    preview_parts:[6,1,2,0,5,3,4].map(part_index=>({...result.preview_parts[0],part_index})),
    reports:edges.map(([socket_part,peg_part])=>({...result.reports[0],socket_part,peg_part})),
  };
  assert.equal(canExport(full,6),true);
  assert.equal(canExport({...full,assembly_order:[1,2,3,4,5,6]},6),false,'upper torso must exist before head');
  assert.equal(canExport({...full,assembly_order:[6,1,2,3,4,4]},6),false);
  for (const patch of [{socket_part:7},{socket_part:1},{peg_part:undefined},{peg_part:2}]) {
    assert.equal(canExport({...full,reports:[{...full.reports[0],...patch},...full.reports.slice(1)]},6),false);
  }
  assert.equal(canExport({...full,reports:full.reports.map(r=>({...r,socket_part:r.peg_part,peg_part:r.socket_part}))},6),true);
});

test('joint close-up uses the two actual owners including peg zero and reordered limbs', () => {
  assert.deepEqual(inspectPair([3,1,0,2],{socket_part:1,peg_part:2}), [3,0]);
  assert.deepEqual(inspectPair([3,1,0,2],{socket_part:2,peg_part:0}), [3,1]);
  assert.equal(inspectPair([0,1],{socket_part:0,peg_part:3}), null);
  assert.equal(inspectPair([1,2],{socket_part:2,peg_part:2}), null);
  assert.equal(inspectPair([0,1],{}), null);
  assert.deepEqual(toggleHidden([3,1], 1), [3]);
  assert.deepEqual(toggleHidden([3], 0), [3,0]);
  assert.deepEqual(toggleHidden([], 2, 1), [], 'showing a part hidden by solo leaves solo mode and shows that part');
  assert.deepEqual(toggleHidden([], 1, 1), [1]);
});

test('editing the joint or clearance invalidates pending preview and layout tickets', async () => {
  for (const patch of [{joint: 'square_auto'}, {joint: 'square'}, {radial_clear: 0.2}] as const) {
    const session = createSplitSession();
    const pending = readLayout(session, result, async () => ({result_id: 7}));
    const preview = session.current();
    const changed = editFit<CutSpecDto>({...seam, radial_clear: 0.15}, cut => ({...cut, ...patch}), session.invalidate);
    assert.equal(preview(), false);
    assert.equal(await pending, null);
    assert.deepEqual(changed, {...seam, radial_clear: 0.15, ...patch});
  }
});

test('legacy square cuts require closed parts even when the result id is current', () => {
  const report = {...result.reports[0], joints:[{...result.reports[0].joints[0],kind:'square_auto'}]};
  const square = {...result, reports:[report]};
  assert.equal(canExport(square, 0), true);
  assert.equal(canExport({...square,all_watertight:false}, 0), false);
  assert.equal(canExport({...square,reports:[{...report,watertight_b:false}]}, 0), false);
  assert.equal(canExport({...result,all_watertight:false}, 0), true);
});
