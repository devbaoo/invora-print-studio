import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Vector3 } from 'three';
import { createSplitSession, matchesBasis, readLayout } from '../src/lib/splitSession.ts';
import { DEFAULT_POWER_SETTINGS as power, DEFAULT_PRESET_REQUEST as req } from '../src/lib/types.ts';
import { plateMatrix, plateOptions, plateMembers, promptDestinations, writePreset, requiredMargin } from '../src/lib/plateLayout.ts';

const pose = (part_index:number) => ({ part_index, quat:[0,0,Math.SQRT1_2,Math.SQRT1_2], translation:[35,230,6] });
const plate = (...ids:number[]) => ({ placements:ids.map(pose), margin_mm:10 });
const base = { req, power, margin:10 };

test('rotate absolute CAD points before translation and project onto the fixed bed, not part bounds', () => {
  const matrix = plateMatrix(pose(1));
  const point = new Vector3(4,5,-6).applyMatrix4(matrix);
  assert.ok(point.distanceTo(new Vector3(-100,0,-104)) < 1e-8);
  assert.ok(new Vector3(1,0,0).transformDirection(matrix).distanceTo(new Vector3(0,0,-1)) < 1e-8);
});

test('plates cover the original indices exactly once and never merge incompatible profiles', () => {
  const custom = {...base, req:{...req, material:'Tpu'}, margin:18};
  const settings = [custom,base,custom];
  assert.deepEqual(plateOptions(settings),{margins:[18,10,18],groups:[0,1,0]});
  assert.deepEqual(plateMembers([plate(2),plate(0),plate(1)],settings),[custom,custom,base]);
  for (const invalid of [[plate(0),plate(1)], [plate(0,2),plate(0)], [plate(0,1),plate(2)], [plate(0,2),plate(3)], [plate(),plate(0,2),plate(1)]]) {
    assert.throws(() => plateMembers(invalid,settings));
  }
});

test('explicit brim reserves space pending analysis, auto brim is checked against actual margin', () => {
  assert.equal(requiredMargin(req),10);
  assert.equal(requiredMargin({...req,brim_width_mm:16}),18);
  assert.equal(requiredMargin(req,{brim_type:'outer_only',brim_width_mm:15}),17);
  assert.equal(requiredMargin(req,{brim_type:'no_brim',brim_width_mm:15}),10);
});

test('analysis for another plate cannot refresh the preset even with the same split ID', async () => {
  const first = {result_id:8,plate_index:0,smooth:false,req};
  const second = {...first,plate_index:1};
  assert.equal(matchesBasis(first,second),false);
  assert.equal(matchesBasis(first,{...first,req:{...req,printer:'Other printer'}}),false);
  assert.equal(await readLayout(createSplitSession(),first,async()=>second),null);
});

test('preset view ignores assembly isolation and hidden IDs on another plate', async () => {
  const { reviewVisibility } = await import('../src/lib/plateLayout.ts');
  const isolated={isolatedPart:1,hiddenPartIds:[0],selectedPartId:1};
  const all={isolatedPart:null,hiddenPartIds:[],selectedPartId:null};
  assert.deepEqual(reviewVisibility(false,plate(0),isolated),all);
  assert.deepEqual(reviewVisibility(true,plate(0),isolated),all);
  assert.deepEqual(reviewVisibility(true,plate(1),isolated),isolated);
  assert.deepEqual(reviewVisibility(true,undefined,isolated),isolated);
});

test('show all destinations before saving, require explicit consent for collisions', async () => {
  const paths = ['a_ban-01.3mf','a_ban-02.3mf'];
  let message = '';
  const deny = async (text:string) => {message = text; return false;};
  assert.equal(await promptDestinations({paths,existing:[paths[1]]},'en',deny),null);
  for (const path of paths) assert.ok(message.includes(path));
  assert.match(message,/replace/i);
  assert.equal(await promptDestinations({paths,existing:[]},'vi',async()=>true),false);
  assert.equal(await promptDestinations({paths,existing:[paths[1]]},'vi',async()=>true),true);
});

test('preset overwrite retries only confirmed collisions while the selected analysis is current', async () => {
  for (const allow of [true,false]) for (const stale of [true,false]) {
    const calls:boolean[]=[];
    let current=true;
    const outcome = await writePreset(async overwrite => {
      calls.push(overwrite);
      if (!overwrite) throw 'PRESET_EXISTS:Process X';
      return 'saved';
    }, () => current, async name => {assert.match(name,/Process X/); current=!stale; return allow;});
    assert.deepEqual(calls,allow&&!stale ? [false,true] : [false]);
    assert.equal(outcome,allow&&!stale ? 'saved' : null);
  }
  await assert.rejects(writePreset(async()=>{throw new Error('Disk full');},()=>true,async()=>true),/Disk full/);
});

test('unselected plate stays blocked until wide brim is repacked, reset does not affect siblings', async () => {
  const { rememberPlate, needsRepack } = await import('../src/lib/plateLayout.ts');
  const plates = [plate(1,2),plate(0)];
  const members = [base,base,base];
  const wide = {...base,req:{...req,brim_width_mm:18},margin:20};
  const updated = rememberPlate(members,plates[0],wide);
  assert.deepEqual(updated,[base,wide,wide]);
  assert.equal(needsRepack(plates,updated),true);
  assert.equal(needsRepack(plates,members),false);
  const packed = [{...plate(2),margin_mm:20},plates[1],{...plate(1),margin_mm:20}];
  assert.equal(needsRepack(packed,updated),false);
  assert.deepEqual(plateMembers(packed,updated),[wide,base,wide]);
});

test('brim parsing matches string-array overrides and native f32 tolerance; recovery keeps other edits', async () => {
  const { resetWideBrims, needsRepack } = await import('../src/lib/plateLayout.ts');
  const eff={brim_type:'outer_only',brim_width_mm:15};
  assert.equal(requiredMargin(req,eff,{brim_type:['no_brim'],brim_width:['12']}),10);
  assert.equal(requiredMargin(req,eff,{brim_width:['11']}),13);
  assert.equal(needsRepack([{...plate(0),margin_mm:10.299999}],[{...base,margin:10.3}]),false);
  const custom = {...base,margin:72,req:{...req,material:'Tpu',brim_width_mm:70,brim_override:'OuterOnly',custom_overrides:{brim_width:'70',wall_loops:'4'}}};
  const reset=resetWideBrims([base,custom]);
  assert.equal(reset[1].req.material,'Tpu');
  assert.deepEqual(reset[1].req.custom_overrides,{wall_loops:'4'});
  assert.equal(reset[1].margin,10);
  assert.equal(reset[1].req.brim_override,'Auto');
  assert.equal(reset[0],base);
  assert.equal(custom.req.brim_width_mm,70);
});
