import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { createServer } from 'vite';
import { DEFAULT_PRESET_REQUEST, DEFAULT_POWER_SETTINGS } from '../src/lib/types.ts';

const vite = await createServer({
  configFile: false, root: resolve(import.meta.dirname, '..'), esbuild: { jsx: 'automatic' },
  server: { middlewareMode: true, hmr: false, ws: false, watch: null },
  optimizeDeps: { noDiscovery: true },
});
after(() => vite.close());
const { PresetTab } = await vite.ssrLoadModule('/src/tabs/PresetTab.tsx');
const { CostTab } = await vite.ssrLoadModule('/src/tabs/CostTab.tsx');
const { PrintBasis } = await vite.ssrLoadModule('/src/components/PrintBasis.tsx');
test('active basis explicitly identifies the assembly display vs analyzed export and sampled contact', () => {
  const data = {result_id:74, arranged:true, mesh_summary:{bbox_mm:[200,147,116],part_count:7},
    analysis:{bed_contact_mm2:36.88, bed_contact_by_body_mm2:[0.7,0.68]},
    cost:{total_vnd:45000}, min_wall_mm:3.45, joint_count:6};
  const markup = (patch={}) => renderToStaticMarkup(createElement(PrintBasis,{lang:'en',active:true,data,...patch}));
  const html=markup();
  assert.match(html,/Export layout/);
  assert.match(html,/7 parts/);
  assert.match(html,/6 joints/);
  assert.match(html,/assembly/i);
  assert.match(html,/0\.30 mm/);
  assert.match(html,/36\.88/);
  assert.match(html,/3\.45/);
  for(const props of [{active:false},{busy:true},{error:'changed'}]) assert.doesNotMatch(markup(props),/36\.88/);
});
const bundle = {
  warnings: ['duplicate 962120', 'duplicate 962120'],
  validation: { valid:true, errors:[], warnings:['validator check'] },
  effective: {wall_loops:3, infill_density_pct:12, layer_height_mm:'0.12', brim_width_mm:8},
  notices: [
    {code:'arc',kind:'auto',vi:'Đã bật cung tròn',en:'Arc enabled'},
    {code:'arc',kind:'auto',vi:'Đã bật cung tròn',en:'Arc enabled'},
    {code:'fan',kind:'action',vi:'Kiểm tra quạt',en:'Check fan'},
  ],
};
function render(lang:string, patch={}) {
  return renderToStaticMarkup(createElement(PresetTab,{lang,req:DEFAULT_PRESET_REQUEST,catalog:[],crealityInstalled:true,bundle:{...bundle,...patch}}));
}
test('localized automatic settings and operator checks appear once, not repeated as raw warnings', () => {
  const vi=render('vi');
  assert.equal(vi.split('Đã bật cung tròn').length,2);
  assert.ok(!vi.includes('duplicate 962120'));
  assert.match(vi,/Kiểm tra quạt/);
  assert.match(vi,/validator check/);
  assert.match(vi,/Đã áp dụng/);
  const en=render('en');
  assert.match(en,/Check fan/);
  assert.equal(en.split('Arc enabled').length,2);
  assert.ok(!en.includes('Kiểm tra quạt'));
});
test('legacy warnings are not dropped; invalid schema blocks export and installation', () => {
  const html=render('en',{notices:undefined,validation:{valid:false,errors:['Invalid support'],warnings:[]}});
  assert.equal(html.split('duplicate 962120').length,2);
  assert.match(html,/Invalid support/);
  assert.equal(html.match(/<button[^>]* disabled=""/g)?.length,2);
});
test('a split estimate never exposes the original-file slicer action', () => {
  const cost={total_vnd:900,per_unit_vnd:900,filament_vnd:800,power_vnd:100,print_hours:1,kwh:0.2,filament_g:7,source:'Estimate'};
  const html=renderToStaticMarkup(createElement(CostTab,{lang:'en',splitBasis:true,req:DEFAULT_PRESET_REQUEST,power:DEFAULT_POWER_SETTINGS,catalog:[],slicerName:'Creality',cost}));
  assert.ok(!html.includes('Creality CLI'));
  const updating=renderToStaticMarkup(createElement(CostTab,{lang:'en',splitBasis:true,refreshing:true,req:DEFAULT_PRESET_REQUEST,power:DEFAULT_POWER_SETTINGS,catalog:[],cost}));
  assert.ok(updating.includes('type="range"'));
  assert.ok(!updating.includes('900 ₫'));
});

test('quality plate edits expose nozzle and brim but never a companion filament install', () => {
  const html = renderToStaticMarkup(createElement(PresetTab, {lang:'en',req:DEFAULT_PRESET_REQUEST,catalog:[],
    crealityInstalled:true,bundle,printPlate:true}));
  assert.match(html,/Nozzle/);
  assert.match(html,/Bed brim \(mm\)/);
  assert.doesNotMatch(html,/Include Easy-Peel filament preset/i);
});

test('plate presets can be corrected while loading or failed; narrow nozzles offer only valid layers',()=>{
  const renderNarrow = (patch={}) => renderToStaticMarkup(createElement(PresetTab, {lang:'en',
    req:{...DEFAULT_PRESET_REQUEST,nozzle:'0.2'},catalog:[],crealityInstalled:true,printPlate:true,...patch}));
  for (const patch of [{busy:true},{bundleError:'Bad layer'},{bundle:{...bundle,effective:{...bundle.effective,layer_height_mm:'0.20'}}}]) {
    const html=renderNarrow(patch);
    assert.match(html,/>Auto<\/button>/);
    assert.match(html,/0\.10 mm/);
    assert.doesNotMatch(html,/>0\.(08|12|16|20|24|28)<\/button>/);
    assert.doesNotMatch(html,/<select[^>]+disabled/);
    assert.equal(html.match(/<button[^>]* disabled=""/g)?.length,2);
  }
  assert.doesNotMatch(renderNarrow({bundle}),/<button[^>]* disabled=""/);
});

test('quality plates explicitly use one material and legacy users can still select interface material',()=>{
  const plate = renderToStaticMarkup(createElement(PresetTab, {lang:'en',req:DEFAULT_PRESET_REQUEST,catalog:[],
    crealityInstalled:true,printPlate:true,bundle}));
  assert.match(plate,/Single material.*purge tower/i);
  assert.match(plate,/>0.28<\/button>/);
  for (const [nozzle,stock] of [['0.6','0.30'],['0.8','0.40']]) {
    const html=renderToStaticMarkup(createElement(PresetTab,{lang:'en',req:{...DEFAULT_PRESET_REQUEST,nozzle},catalog:[],printPlate:true}));
    assert.ok(html.includes(`${stock} mm`));
    assert.doesNotMatch(html,/>0\.(08|12|16|20|24|28)<\/button>/);
  }
  assert.doesNotMatch(plate,/PETG \/ PLA|PLA \/ PETG/);
  assert.match(render('en'),/PETG \/ PLA/);
});
