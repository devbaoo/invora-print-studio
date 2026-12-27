import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { createServer } from 'vite';

// Load the actual inspector (TSX/CSS imports) without opening a browser or listening on a port.
const vite = await createServer({
  configFile: false, root: resolve(import.meta.dirname, '..'), esbuild: { jsx: 'automatic' },
  server: { middlewareMode: true, hmr: false, ws: false, watch: null },
  optimizeDeps: { noDiscovery: true },
});
after(() => vite.close());
const { SplitTab } = await vite.ssrLoadModule('/src/tabs/SplitTab.tsx');
const seam = {
  id: 7, label: 'Neck', enabled: true, origin: [0,0,0], normal: [0,0,1], radius_mm: null,
  joint: 'keyed', stroke_kind: 'seam', closed_contour: true,
  stroke: [[1,0,0],[0,1,0],[-1,0,1],[0,-1,0]],
};
const plane = { ...seam, id: 12, stroke_kind: undefined, closed_contour: false, stroke: undefined };
const result = {
  result_id: 4, part_count: 2, all_watertight: true, warnings: [],
  preview_parts: [{ part_index: 1, name: 'Head' }, { part_index: 0, name: 'Torso' }],
  reports: [{
    peg_part: 1, socket_part: 0,
    joints: [{ id: 0, kind: 'KeyedPeg', depth_mm: 4, radius_mm: 2 }],
    watertight_a: true, watertight_b: true, min_wall_ok: true, warnings: [],
    interlock_depth_mm: 3.76, measured_radial_clear_mm: 0.19, measured_axial_clear_mm: 0.24,
    min_measured_wall_mm: 2.5, volume_error_pct: 0.1, cap_gap_mm: 0.001,
  }],
};
const render = (props = {}) => renderToStaticMarkup(createElement(SplitTab, {
  params: { radial_clear: 0.2, axial_clear: 0.25, arrange_plate: false },
  lang: 'vi', tool: 'orbit', modelBounds: { min: [0,0,0], max: [1,1,1] },
  cuts: [seam, { ...plane, enabled: false }], selectedCutId: 7, selectedPointIndex: 2,
  hiddenCutIds: [], hiddenPartIds: [], selectedPartId: 1, isolatedPart: null,
  resultIsSurface: true, canExport: true, explodeMm: 18, ...props,
}));
const text = (html: string) => html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ');

test('surface editor follows selected seam, counts enabled cuts, excludes planar and dovetail controls', () => {
  const html = render();
  assert.match(text(html), /Gốc cổ.*Đầu và cổ/);
  assert.match(text(html), /Chốt khóa.*Chốt côn/);
  assert.match(text(html), /Xem trước 2 phần/);
  assert.doesNotMatch(text(html), /Đuôi én|Hướng mặt cắt/);
  assert.match(html, /value="0,20"/);
  assert.match(html, /value="0,25"/);
});

test('numeric edits require a selected knot, removal preserves at least four points', () => {
  const buttons = (html: string) => html.match(/<button[^>]+aria-label="Remove point"[^>]*>/)?.[0];
  const html = render({ lang: 'en' });
  assert.match(html, /Move point/);
  assert.match(buttons(html) ?? '', /disabled/);
  const editable = render({ lang: 'en', cuts: [{ ...seam, stroke: [...seam.stroke, [1, -1, 1]] }] });
  assert.ok(buttons(editable) && !buttons(editable)?.includes('disabled'));
  assert.doesNotMatch(render({ lang: 'en', selectedPointIndex: null }), /Move point/);
});

test('live displacement and reset are keyed to the selected seam, not the global undo stack', () => {
  const initialStroke = [...seam.stroke, [1,-1,1]];
  const html = render({ pointDragMm: 1.2, initialStroke });
  assert.match(text(html), /\+1,20 mm/);
  const reset = (html: string) => html.match(/<button[^>]+aria-label="Đặt lại đường cắt"[^>]*>/)?.[0];
  assert.ok(reset(html) && !reset(html)?.includes('disabled'));
  assert.match(reset(render({initialStroke: seam.stroke})) ?? '', /disabled/);
});

test('drawing instructions and failed cuts give a localized next step', async () => {
  const { SplitError } = await vite.ssrLoadModule('/src/lib/api.ts');
  assert.match(text(render({tool:'seam'})), /Kéo một hoặc nhiều nét.*tự căn chỉnh và khép vòng/);
  assert.match(text(render({tool:'seam',lang:'en'})), /Drag one or more strokes.*align and close the loop automatically/);
  assert.match(SplitError.from('No cut succeeded: No room for a joint','vi').message,/Chưa tách được phần nào/);
  assert.match(SplitError.from('seam::loop:A detail crosses the seam','vi').message,/chi tiết/);
  assert.match(SplitError.from('seam::loop:No single separating loop','en').message,/longer stroke/);
  assert.match(SplitError.from('seam::loop:Stroke is ambiguous; trace a single branch','vi').message,/nhiều vòng/);
  assert.match(SplitError.from('seam::loop:Open seam; repair the source mesh','vi').message,/lưới/);
  assert.match(SplitError.from('seam::loop:Select one connected body','en').message,/separate object/);
});

test('separate strokes reach the native completion command unmerged; single strokes stay compatible', async () => {
  const { strokeToCut } = await vite.ssrLoadModule('/src/lib/api.ts');
  const calls = [];
  globalThis.window = { __TAURI_INTERNALS__: { invoke: async (cmd, args) => { calls.push([cmd, args]); return seam; } } };
  const front = [[-8,-12,1],[0,-12,1],[8,-12,1]], back = [[8,12,1],[0,12,1],[-8,12,1]];
  try {
    await strokeToCut([...front, ...back], [], [0,1,0], false, 'complete', 'vi', [front, back]);
    await strokeToCut(front, [], [0,1,0], false, 'complete', 'en');
  } finally {
    delete globalThis.window;
  }
  assert.deepEqual(calls.map(([cmd]) => cmd), ['stroke_to_cut_cmd', 'stroke_to_cut_cmd']);
  assert.deepEqual(calls[0][1].strokes, [front, back]);
  assert.deepEqual(calls[0][1].points, [...front, ...back]);
  assert.equal(calls[0][1].intent, 'complete');
  assert.equal(calls[1][1].strokes, undefined);
});

test('a mixed or unfinished plan cannot run a preview', () => {
  for (const html of [render({ cuts: [seam, plane] }), render({ draftActive: true })]) {
    assert.ok(html.split('<button').some(button => /disabled/.test(button) && /Xem trước/.test(button)));
  }
});

test('legacy plane retains transform, dovetail, color and patch workflow', () => {
  const html = render({ lang: 'en', cuts: [plane], selectedCutId: plane.id, colorCount: 3 });
  assert.match(text(html), /Dovetail/);
  assert.match(text(html), /Azimuth/);
  assert.match(text(html), /Split by Color/);
});

test('reordered preview uses actual pair, measured clearances and localized visibility', () => {
  const html = render({ showSplit: true, result, hiddenPartIds: [1] });
  assert.match(text(html), /Ghép lại.*Tách rời/);
  assert.match(text(html), /Chốt: Đầu và cổ.*Lỗ: Thân/);
  assert.match(text(html), /Chốt khóa.*2,00 mm.*chốt dài 3,76 mm.*lỗ sâu 4,00 mm/);
  assert.match(text(html), /0,19 mm.*0,24 mm/);
  assert.match(html, /aria-label="Hiện Đầu và cổ"/);
  assert.doesNotMatch(text(html), /Gợi ý tự động|Làm mượt/);
});

test('assembly order follows solver part indices rather than list or cut order', () => {
  const preview = {
    ...result, part_count: 3, assembly_order: [2, 1], reports: [...result.reports, { ...result.reports[0], peg_part: 2 }],
    preview_parts: [...result.preview_parts, { part_index: 2, name: 'Left arm' }],
  };
  const html = render({ result: preview, showSplit: true });
  assert.match(text(html), /Thứ tự lắp.*1\. Tay trái.*2\. Đầu và cổ/);
});

test('multi-level inspection uses report endpoints even if the same part has two pegs', () => {
  const preview = {
    ...result, part_count: 3, assembly_order: [2, 1],
    preview_parts: [...result.preview_parts, { part_index: 2, name: 'Upper' }],
    reports: [
      { ...result.reports[0], peg_part: 2, socket_part: 1 },
      { ...result.reports[0], peg_part: 2, socket_part: 0, measured_radial_clear_mm: 0.31 },
    ],
  };
  const props = { result: preview, showSplit: true, lang: 'en', selectedPartId: 2 };
  const first = text(render({ ...props, focusedReportIndex: 0 }));
  assert.match(first, /Peg: Upper\s+Socket: Head and neck/);
  assert.match(first, /peg length 3\.76 mm.*socket depth 4\.00 mm/);
  assert.match(first, /0\.19 mm/);
  assert.doesNotMatch(first, /0\.31 mm/);
  const second = render({ ...props, focusedReportIndex: 1 });
  assert.match(text(second), /Peg: Upper\s+Socket: Torso/);
  assert.match(text(second), /0\.31 mm/);
  assert.match(second, /<select[^>]+aria-label="Connector"/);
});

test('a belt transfers earlier sockets to the upper torso without changing report order', () => {
  const preview = {
    ...result, part_count: 3, assembly_order: [2, 1],
    preview_parts: [result.preview_parts[0], { part_index: 0, name: 'Lower torso' }, { part_index: 2, name: 'Upper torso' }],
    reports: [
      { ...result.reports[0], socket_part: 2 },
      { ...result.reports[0], peg_part: 2 },
    ],
  };
  const html = text(render({ result: preview, showSplit: true }));
  assert.match(html, /Chốt: Đầu và cổ\s+Lỗ: Thân trên/);
  assert.match(html, /Thứ tự lắp.*1\. Thân trên.*2\. Đầu và cổ/);
  assert.match(html, /Thân dưới/);
});

test('five standard cuts and a waist retain the part and connector totals', () => {
  const labels = ['Lower torso', 'Head', 'Right arm', 'Left arm', 'Right leg', 'Left leg', 'Upper torso'];
  const preview = {
    ...result, part_count: 7, assembly_order: [6, 1, 2, 3, 4, 5],
    preview_parts: labels.map((name, part_index) => ({ name, part_index })),
    reports: [6, 6, 6, 0, 0, 0].map((socket_part, i) => ({...result.reports[0], socket_part, peg_part: i + 1})),
  };
  const html = text(render({ result: preview, showSplit: true, focusedReportIndex: 5 }));
  assert.match(html, /7 phần.*6 mối ghép/);
  assert.match(html, /Chốt: Thân trên\s+Lỗ: Thân dưới/);
});

test('missing seam ownership never fabricates a torso socket', () => {
  for (const socket_part of [1, 99, undefined]) {
    const preview = { ...result, reports: [{ ...result.reports[0], socket_part }] };
    const html = render({ result: preview, showSplit: true, canExport: false });
    assert.doesNotMatch(text(html), /Chốt:|Lỗ:|Xem chốt và lỗ/);
  }
});

test('only named conflicts have an error marker and the corrective action remains visible', () => {
  const message = 'Dời đường cắt ra xa khớp.';
  const html = render({ splitError: { message, cutIds: [7] } });
  assert.equal(html.match(/data-conflict="true"/g)?.length, 1);
  assert.match(html, /role="alert"/);
  assert.ok(text(html).includes(message));
  assert.doesNotMatch(render(), /data-conflict="true"/);
});

test('direct analysis action is present only in review and disabled on invalid results', () => {
  const action = (html: string) => html.split('<button').find(b => /Phân tích các phần/.test(b));
  const ready = action(render({ showSplit: true, result }));
  assert.ok(ready && !ready.includes('disabled'));
  assert.match(action(render({ showSplit: true, result, canExport: false })) ?? '', /disabled/);
  assert.equal(action(render()), undefined);
});

test('blocked seam result cannot export or claim a ready fit; color results have no paired seam', () => {
  const invalid = render({ showSplit: true, canExport: false, result: { ...result, reports: [] } });
  assert.doesNotMatch(text(invalid), /Chốt:|Lỗ:/);
  assert.ok(invalid.split('<button').every(button => !/Xuất .3mf|Mở trong SolidCraft/.test(button) || /disabled/.test(button)));
  const color = render({ showSplit: true, result, resultIsSurface: false, lang: 'en' });
  assert.doesNotMatch(text(color), /Peg:|Socket:/);
  assert.match(text(color), /Smooth/);
});
