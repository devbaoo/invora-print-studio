import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Vector3, Ray, Mesh, BufferGeometry, Float32BufferAttribute } from 'three';
import * as edit from '../src/lib/studioGeometry.ts';
test('inactive handles stay distinct at full-figure scale, but grow in a close-up',()=>{
  assert.ok(edit.knotRadiusPx(false,.37)<2.6);
  assert.ok(edit.knotRadiusPx(false,.08)>=4);
  assert.ok(edit.knotRadiusPx(true,.37)>5);
});

test('surface picker selects nearest actual visible triangle, including translated parts',()=>{
  const mesh = new Mesh(new BufferGeometry().setAttribute('position',new Float32BufferAttribute([
    1,0,0, 4,0,0, 4,4,0,
    1,0,2, 4,0,2, 4,4,2,
  ],3)));
  mesh.position.set(10,0,1);
  const pick=edit.surfacePicker(mesh);
  const ray=new Ray(new Vector3(12,1,10),new Vector3(0,0,-1));
  assert.deepEqual(pick(ray)?.point.toArray(),[12,1,3]);
  assert.ok(pick(ray)?.normal.equals(new Vector3(0,0,1)));
  mesh.visible=false;
  assert.equal(pick(ray),null);
});

const knots: [number,number,number][] = [[11,10,30],[15,12,32],[15,16,31],[11,18,30]];

test('drag edits a single nonplanar surface anchor, recalculates centroid and leaves the source untouched',()=>{
  const patch = edit.changeKnot(knots,1,[15,12,35]);
  assert.deepEqual(patch.stroke,[[11,10,30],[15,12,35],[15,16,31],[11,18,30]]);
  assert.deepEqual(patch.origin,[13,14,31.5]);
  assert.equal(knots[1][2],32);
  assert.equal(edit.changeKnot(knots,1,null),null);
  const extended=edit.changeKnot(knots,2,[16,14,32],true);
  assert.deepEqual(edit.changeKnot(extended.stroke,2,null).stroke,knots);
});

test('surface draft requires deliberate close and 4–128 finite, non-repeated anchors',()=>{
  assert.equal(edit.canSubmitSeam(knots,false),false);
  assert.equal(edit.canSubmitSeam(knots,true),true);
  assert.equal(edit.canSubmitSeam(knots.slice(1),true),false);
  assert.equal(edit.canSubmitSeam([...knots,knots[0]],true),false);
  assert.equal(edit.canSubmitSeam([...knots,[NaN,2,2]],true),false);
  assert.equal(edit.canSubmitSeam(Array.from({length:129},(_,i)=>[i,0,0]),true),false);
});

test('every gesture is submitted as its own stroke and a gap between strokes never blocks the draft',()=>{
  type P = [number,number,number];
  const front = {cad:[[-11,-12,0],[-9,-12,0],[-7,-12,0]] as P[], nrm:[[0,-1,0],[0,-1,0],[0,-1,0]] as P[]};
  const back = {cad:[[11,12,0],[9,12,0]] as P[], nrm:[[0,1,0],[0,1,0]] as P[]};
  const click = {cad:[[0,12,0]] as P[], nrm:[[0,1,0]] as P[]};
  const draft = edit.draftPayload([front,{cad:[],nrm:[]},back,click]);
  assert.deepEqual(draft.strokes,[front.cad,back.cad,click.cad],'no stroke is merged with, or bridged to, another');
  assert.deepEqual(draft.points,[...front.cad,...back.cad,...click.cad]);
  assert.deepEqual(draft.normals,[...front.nrm,...back.nrm,...click.nrm]);
  assert.notEqual(draft.strokes[0],front.cad,'the payload never aliases the live draft');
  assert.deepEqual(edit.draftPayload([]).strokes,[]);
  assert.equal('draftGap' in edit,false,'distant strokes are aligned by the engine, not rejected by the viewport');
});

test('flag a large surface jump within a rejected draft, not a normal segment',()=>{
  assert.equal(edit.strokeJump([[0,0,0],[1,0,0],[2,0,0],[3,0,0]]),null);
  assert.equal(edit.strokeJump([[0,0,0],[1,0,0],[2,0,0],[3,12,0],[4,12,0]]),2);
});

test('draft history undoes a closed loop to its open form, then redoes closure',()=>{
  const history=edit.createDraftHistory<number>();
  history.push([1,2,3,4],false);
  history.push([1,2,3,4],true);
  assert.deepEqual(history.undo(),{paths:[1,2,3,4],closed:false});
  assert.deepEqual(history.redo(),{paths:[1,2,3,4],closed:true});
  history.undo();
  history.push([1,2,3,4,5],false);
  assert.equal(history.redo(),null);
});

test('draft user tint picks only the connected branch crossed by its local loop',()=>{
  const square=(x:number,z:number)=>[[x-1,-1,z],[x+1,-1,z],[x+1,1,z],[x-1,1,z]];
  const tube=(x:number)=>{
    const [a,b]=[square(x,-1),square(x,2)];
    return a.flatMap((v,i)=>[v,b[i],a[(i+1)%4],a[(i+1)%4],b[i],b[(i+1)%4]]).flat();
  };
  const mesh=edit.draftSurface(new Float32Array([...tube(0),...tube(6)]));
  const mask=mesh(new Vector3(0,0,0),new Vector3(0,0,1),square(0,0).map(p=>new Vector3(...p)));
  assert.equal(mask[0],0);
  assert.equal(mask[1],1);
  assert.equal(mask[25],0);
});

test('joint focus uses the actual centres of both mating features after independent part translations',()=>{
  const pair=edit.jointPair([120,45,81],{cx:115,cy:51,zBase:2},new Vector3(0,0,0),new Vector3(12,20,-4));
  assert.deepEqual(pair.socket.toArray(),[5,79,6]);
  assert.deepEqual(pair.peg.toArray(),[17,99,2]);
});

test('drags do not commit after cancellation; pointer-up always includes its last sample',()=>{
  const drag={pointerId:3,x:10,y:50};
  assert.equal(edit.endsDrag(drag,{pointerId:4,clientX:12,clientY:90},false), false);
  assert.equal(edit.endsDrag(drag,{pointerId:3,clientX:19,clientY:90},true),false);
  assert.equal(edit.endsDrag(drag,{pointerId:3,clientX:10,clientY:50},false),false);
  assert.equal(edit.endsDrag(drag,{pointerId:3,clientX:30,clientY:50},false),true);
});

test('a waist can take earlier sockets and a later cut can transfer an earlier peg',()=>{
  const reports = [
    {socket_part:6,peg_part:1,joints:[{}]}, // neck now mates with the upper body
    {socket_part:6,peg_part:2,joints:[{}]},
    {socket_part:0,peg_part:6,joints:[{}]},
    {socket_part:2,peg_part:0,joints:[{}]}, // direction reversed wrt root
  ];
  const ids = [0,1,2,6];
  assert.equal(edit.visibleJoint(reports,ids,1,null),reports[0]);
  assert.equal(edit.visibleJoint(reports,ids,6,2),reports[2]);
  assert.equal(edit.visibleJoint(reports,[0,2],2,null),reports[3]);
  assert.equal(edit.visibleJoint(reports,[1,2],1,null),undefined);
  assert.equal(edit.visibleJoint(reports,[6,2],1,0),undefined);
  assert.equal(edit.visibleJoint([{joints:[{}]}],ids,null,null),undefined);
  assert.equal(edit.visibleJoint([{socket_part:2,peg_part:2,joints:[{}]}],ids,2,null),undefined);
  assert.equal(edit.visibleJoint([{socket_part:6,peg_part:1,joints:[]}],ids,1,null),undefined);
});

test('exploded translations preserve the cumulative signed offset of both owners, not unit vectors',()=>{
  const socket=edit.explodeOffset([0,0,1],18);
  const peg=edit.explodeOffset([0,-1,1],18);
  const pair=edit.jointPair([120,45,81],{cx:115,cy:51,zBase:2},socket,peg);
  assert.deepEqual(pair.socket.toArray(),[5,97,6]);
  assert.deepEqual(pair.peg.toArray(),[5,97,24]);
  const assembled=edit.explodeOffset([0,-1,1],0);
  assert.equal(assembled.length(),0);
});

test('only the enabled rejected guides are red, including hidden conflicts and cut id zero',()=>{
  const errors=[0,23];
  const hidden=[0,1];
  const guide=(id:number, enabled=true)=>edit.guideState({id,enabled},hidden,errors);
  assert.equal(guide(0),'conflict');
  assert.equal(guide(23),'conflict');
  assert.equal(guide(1),'hidden');
  assert.equal(guide(4),'visible');
  assert.equal(guide(23,false),'hidden');
  assert.equal(edit.guideState({id:0,enabled:true},hidden,[]),'hidden');
});

test('draft ownership shows the smaller full arm instead of recolouring it as waist-above',()=>{
  const upper=new Uint8Array([1,1,1,1,0]);
  const arm=new Uint8Array([1,1,0,0,0]);
  const head=new Uint8Array([0,0,0,1,0]);
  const layers=[{mask:arm,id:1},{mask:head,id:2},{mask:upper,id:6}];
  const painted=new Uint8Array(5);
  for(const layer of edit.coverageOrder(layers)) layer.mask.forEach((v,i)=>{if(v) painted[i]=layer.id;});
  assert.deepEqual([...painted],[1,1,6,2,0]);
});

test('unassigned seam errors highlight only a submitted draft and disappear after undo',()=>{
  const error={cutIds:[]};
  assert.equal(edit.draftConflict(error,true,true),true);
  assert.equal(edit.draftConflict({cutIds:[0]},true,true),false);
  assert.equal(edit.draftConflict(error,false,true),false);
  assert.equal(edit.draftConflict(error,true,false),false);
  assert.equal(edit.draftConflict(null,true,true),false);
});
