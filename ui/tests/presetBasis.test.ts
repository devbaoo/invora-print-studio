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
const { CostTab, readQuoteField } = await vite.ssrLoadModule('/src/tabs/CostTab.tsx');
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
  assert.match(html,/Print priority/);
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
  assert.equal(plate.match(/>0\.28<\/button>/g)?.length, 1);
  for (const [nozzle,stock] of [['0.6','0.30'],['0.8','0.40']]) {
    const html=renderToStaticMarkup(createElement(PresetTab,{lang:'en',req:{...DEFAULT_PRESET_REQUEST,nozzle},catalog:[],printPlate:true}));
    assert.ok(html.includes(`${stock} mm`));
    assert.doesNotMatch(html,/>0\.(08|12|16|20|24|28)<\/button>/);
  }
  assert.doesNotMatch(plate,/PETG \/ PLA|PLA \/ PETG/);
  assert.match(render('en'),/PETG \/ PLA/);
});

const fullCost = {
  filament_g: 55, model_g: 15, support_g: 40, filament_vnd: 9075, kwh: 0.45, power_vnd: 1200,
  machine_vnd: 9000, labor_vnd: 5000, failure_vnd: 1000, packaging_vnd: 3000,
  total_vnd: 28275, per_unit_vnd: 28275, print_hours: 3, vat_pct: 8, watts: 150, rate_vnd_per_kwh: 2894,
  source: 'Override', source_detail: 'manual override', batch_qty: 1, price_per_kg_vnd: 165000,
  auto_model_g: 15, auto_support_g: 5, auto_hours: 2,
  pricing: {
    cost_per_unit_vnd: 28275, price_low_vnd: 40000, price_suggested_vnd: 57000, price_high_vnd: 81000,
    margin_low_pct: 35, margin_pct: 50, margin_high_pct: 65, platform_fee_pct: 0, profit_per_unit_vnd: 28725,
    market_price_vnd: null, market_margin_pct: null, market_profit_vnd: null,
    suggested_above_market: false, market_below_cost: false,
  },
};
const business = {
  machine_vnd_per_hour: 3000, labor_vnd_per_hour: 30000, labor_minutes: 10, failure_pct: 5,
  packaging_vnd: 3000, margin_pct: 50, platform_fee_pct: 0, market_price_vnd: null,
};
const overrides = { total_g: null, model_g: null, support_g: 40, hours: null, price_per_kg: null };
function renderCost(lang:string, patch={}, cost:any=fullCost) {
  return renderToStaticMarkup(createElement(CostTab,{
    lang, req:DEFAULT_PRESET_REQUEST, power:DEFAULT_POWER_SETTINGS, catalog:[], slicerName:null, slicing:false,
    cost, overrides, business, onChangeInputs(){}, onRecordActual(){}, ...patch,
  }));
}
test('cost tab shows overrides, shop costs, a selling price and the manual-source badge', () => {
  const vi = renderCost('vi');
  assert.match(vi, /Nhập tay/);
  assert.match(vi, /Báo giá này/);
  assert.match(vi, /Support \(g\)/);
  assert.match(vi, /value="40"/);               // the typed support override
  assert.match(vi, /placeholder="tự tính 5\.0"/);  // automatic support stays visible
  assert.match(vi, /Dùng số tự tính/);          // reset only appears with an override
  assert.match(vi, /Khấu hao máy/);
  assert.match(vi, /Giá bán đề xuất/);
  assert.match(vi, /57\.000|57,000/);           // suggested price
  assert.match(vi, /15\.0 g/);
  assert.match(vi, /40\.0 g/);
  const en = renderCost('en');
  assert.match(en, /Manual/);
  assert.match(en, /Suggested selling price/);
  assert.ok(!en.includes('Nhập tay'));
});
test('reset button is hidden without overrides and legacy callers still render', () => {
  const none = renderCost('en', { overrides: { model_g:null, support_g:null, hours:null, price_per_kg:null } });
  assert.ok(!none.includes('Use automatic'));
  // A cost from an older backend (no pricing, no breakdown fields) renders without the new sections crashing.
  const legacy = {total_vnd:900,per_unit_vnd:900,filament_vnd:800,power_vnd:100,print_hours:1,kwh:0.2,filament_g:7,source:'Estimate'};
  const html = renderCost('en', {}, legacy);
  assert.ok(!html.includes('Suggested selling price'));
  assert.match(html, /This quote/);
});
test('market price warnings are shown, and split layouts do not offer calibration', () => {
  const below = {...fullCost, pricing:{...fullCost.pricing, market_price_vnd:20000, market_margin_pct:-41, market_below_cost:true}};
  assert.match(renderCost('en', {}, below), /below your cost/);
  const above = {...fullCost, pricing:{...fullCost.pricing, market_price_vnd:40000, market_margin_pct:20, suggested_above_market:true}};
  assert.match(renderCost('en', {}, above), /above the market price/);
  assert.match(renderCost('en'), /Save calibration/);
  assert.ok(!renderCost('en', {splitBasis:true}).includes('Save calibration'));
  const pending = renderCost('en', {refreshing:true});
  assert.match(pending, /Target margin/);
  assert.doesNotMatch(pending, /57[.,]000 ₫|auto 5\.0/);
});
test('preset tab offers the print priority control with localized labels', () => {
  const vi = render('vi');
  assert.match(vi, /Ưu tiên khi in/);
  for (const label of ['Tự động','Chất lượng','Cân bằng','Nhanh']) assert.match(vi, new RegExp(label));
  const en = render('en');
  assert.match(en, /Print priority/);
  assert.match(en, /Quality/);
  assert.match(en, /0\.28/);
});

function inputFor(html: string, label: string) {
  const input = html.match(/<input\b[^>]*>/g)?.find(tag => tag.includes(`aria-label="${label}"`));
  assert.ok(input, label);
  return input;
}
test('whole-plate weight replaces all components, including purge, until cleared', () => {
  const manual = renderCost('en', { overrides: {...overrides, total_g:40} }, {...fullCost, filament_g:40});
  assert.match(inputFor(manual, 'Total filament (g)'), /value="40"/);
  assert.match(inputFor(manual, 'Model (g)'), / disabled=""/);
  assert.match(inputFor(manual, 'Support (g)'), / disabled=""/);
  assert.doesNotMatch(inputFor(manual, 'Time (hours)'), / disabled=""/);
  assert.match(manual, /includes support and purge/i);
  assert.doesNotMatch(manual, /Model: 15\.0 g|Support: 40\.0 g|Purge: 0\.0 g/);
  const components = renderCost('en', {}, {...fullCost, filament_g:58, purge_g:3});
  assert.doesNotMatch(inputFor(components, 'Support (g)'), / disabled=""/);
  assert.match(inputFor(components, 'Support (g)'), /value="40"/);
  assert.match(components, /Purge: 3\.0 g/);
  assert.match(inputFor(components, 'Total filament (g)'), /placeholder="58\.0 g"/);
  assert.match(renderCost('vi'), /Tổng nhựa cả bàn \(g\)/);
});
test('electricity occupies only its own share of the total cost', () => {
  const html = renderCost('en', {}, {...fullCost, total_vnd:25000, filament_vnd:5000, power_vnd:2000});
  assert.match(html, /width:20%/);
  assert.match(html, /width:8%/);
  assert.match(html, /width:72%/);
});
test('achieved margin and market profit differ from the requested margin and suggested profit', () => {
  const pricing = {...fullCost.pricing, margin_pct:50.39, market_price_vnd:20000,
    market_margin_pct:-41.38, market_profit_vnd:-8275, market_below_cost:true};
  const html = renderCost('en', {business:{...business,market_price_vnd:20000}}, {...fullCost,pricing});
  assert.match(html, /Achieved margin/);
  assert.equal(html.split('Suggested selling price').length, 2);
  assert.match(html, /50\.39%/);
  assert.match(html, /Profit at market price/);
  assert.match(html, /-8[.,]275 ₫/);
});
test('quote entries distinguish blank, zero, invalid input and a reachable target', () => {
  assert.equal(readQuoteField('', {nullable:true, positive:true}), null);
  assert.equal(readQuoteField('', {}), 0);
  assert.equal(readQuoteField('0', {nullable:true}), 0);
  for (const text of ['0', '-1', '1e999', 'xyz']) {
    assert.equal(readQuoteField(text, {nullable:true, positive:true}), 'invalidNumber');
  }
  assert.equal(readQuoteField('91', {max:90}), 'aboveMax');
  assert.equal(readQuoteField('90', {max:90, sumWith:10}), 'invalidTarget');
  assert.equal(readQuoteField('90', {max:90, sumWith:8}), 90);
});
test('a saved impossible target keeps both fields editable without showing a suggested quote', () => {
  for (const fee of [10, 14]) {
    const html = renderCost('en', {business:{...business,margin_pct:90,platform_fee_pct:fee}});
    assert.match(html, /below 100%/);
    assert.doesNotMatch(inputFor(html, 'Target margin (% of price)'), / disabled=""/);
    assert.doesNotMatch(inputFor(html, 'Marketplace/payment fee (%)'), / disabled=""/);
    assert.doesNotMatch(html, /57[.,]000 ₫/);
  }
});

test('invalid preset cannot display the previous quote or calibration controls', () => {
  const html=renderCost('vi',{quoteError:'Invalid support material',onEditPreset(){}});
  assert.match(html,/Invalid support material/);
  assert.match(html,/role="alert"/);
  assert.doesNotMatch(html,/57[.,]000|15\.0 g|40\.0 g|type="number"/);
});

test('while a source slice is running, hold batch and power steady without blocking a different plate', () => {
  const controls = (splitBasis:boolean) => renderCost('en',{slicing:true,splitBasis,slicerName:'OrcaSlicer'}).match(/<fieldset[^>]*disabled=""[^>]*>[^]*?<\/fieldset>/g)?.filter(s=>s.includes('type="range"')) ?? [];
  assert.equal(controls(false).length,2);
  assert.equal(controls(true).length,0);
});
