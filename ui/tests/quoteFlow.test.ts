import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as api from '../src/lib/api.ts';
import { DEFAULT_PRESET_REQUEST as req, DEFAULT_POWER_SETTINGS as power, DEFAULT_BUSINESS_SETTINGS as business, DEFAULT_COST_OVERRIDES as empty } from '../src/lib/types.ts';

const measured = { ...empty, total_g: 40, hours: 3, price_per_kg: 165000 };

test('a 40g plate stays at 40g across edits, isolated by batch and file', async () => {
  const load = await api.loadModel('box.stl',req,power);
  assert.ok(load.cost.pricing);
  const manual = await api.setCostInputs(req,power,measured,{...business,market_price_vnd:50000});
  assert.deepEqual([manual.filament_g,manual.filament_vnd,manual.print_hours],[40,6600,3]);
  const [preset,updated] = await api.refreshSource(load,{...req,intent:'Fast'},{...power,printer_watts:200});
  assert.ok(preset?.validation.valid);
  assert.equal(updated.filament_g,40);
  assert.ok(Math.abs(updated.kwh-0.6)<1e-6);
  assert.notEqual((await api.computeCost({...req,batch_qty:2},power,null)).filament_g,40);
  assert.equal((await api.computeCost(req,power,null)).filament_g,40);
  const next = await api.loadModel('another.obj',req,power);
  assert.notEqual(next.cost.filament_g,40);
  assert.equal(next.cost.pricing?.market_price_vnd,null);
});

test('only missing analysis falls back to cost alone; STL and OBJ retain a preset', async () => {
  const commands:string[]=[];
  const old = globalThis.window;
  globalThis.window = {__TAURI_INTERNALS__:{invoke:async (cmd:string)=>{
    commands.push(cmd);return cmd==='generate_preset_cmd' ? [{validation:{valid:true}},{}] : {};
  }}} as any;
  try {
    for (const ext of ['stl','obj']) {
      const [bundle]=await api.refreshSource({file_name:`part.${ext}`,is_3mf:false,analysis:{}} as any,req,power);
      assert.ok(bundle?.validation.valid);
    }
    assert.equal((await api.refreshSource({analysis:null} as any,req,power))[0],null);
    assert.deepEqual(commands,['generate_preset_cmd','generate_preset_cmd','compute_cost_cmd']);
  } finally {globalThis.window=old;}
});

test('manual values are written against the analyzed plate, not the original model', async () => {
  await api.loadModel('source.3mf',req,power);
  const split=await api.splitMulti([],false);
  const calls:any[]=[];
  const old=globalThis.window;
  globalThis.window = {__TAURI_INTERNALS__:{invoke:async (cmd:string,args:any)=>{
    calls.push({cmd,args});return cmd==='analyze_split_cmd' ? args.target : {};
  }}} as any;
  try {
    await api.analyzeSplit(split.result_id,req,power,false,1);
    await api.setCostInputs(req,power,measured,business,split.result_id,1);
    assert.deepEqual(calls[1].args.target,calls[0].args.target);
    assert.ok(calls[1].args.modelId>0);
    await assert.rejects(api.setCostInputs(req,power,measured,business,split.result_id,0));
    await api.recordActual(req,power,40,3);
    assert.equal(calls[2].args.modelId,calls[1].args.modelId);
    await api.invalidateSplit();
    await assert.rejects(api.setCostInputs(req,power,measured,business,split.result_id,1));
  } finally {globalThis.window=old;}
});
