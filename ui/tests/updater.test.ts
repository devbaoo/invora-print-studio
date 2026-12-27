import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { createServer } from 'vite';
import { resolve } from 'node:path';
import { createUpdater } from '../src/lib/updater.ts';
import type { UpdateInfoDto, UpdateProgress, UpdateResult } from '../src/lib/types.ts';

const server = await createServer({configFile:false, root:resolve(import.meta.dirname,'..'), esbuild:{jsx:'automatic'},
  server:{middlewareMode:true,hmr:false,ws:false,watch:null}, optimizeDeps:{noDiscovery:true}});
after(() => server.close());
const { InstallTab } = await server.ssrLoadModule('/src/tabs/InstallTab.tsx');
const info: UpdateInfoDto = {supported:true,current_version:'0.7.0',latest_version:'0.7.1',has_update:true,
  asset_size:10485760,sha256:'ab'.repeat(32),exe_path:'C:\\Tools\\Invora.exe',log_path:'C:\\Tools\\update.log',
  asset_name:'invora-print-studio.exe',release_notes:'New build',published_at:'',repo_used:'devbaoo/invora-print-studio',
  download_url:'https://github.com/devbaoo/invora-print-studio/releases/download/v0.7.1/invora-print-studio.exe', release_url:''};
const acknowledged = {ok:true, message:'',paths:[]};
const host = {
  check:async () => info,
  result:async ():Promise<UpdateResult|null> => null,
  stage:async (_target:string,_onProgress:(p:UpdateProgress)=>void) => acknowledged,
  restart:async (_target:string) => acknowledged,
};
const render = (updater:ReturnType<typeof createUpdater>,lang='vi') => renderToStaticMarkup(createElement(InstallTab,
  {env:null,lang,updater,updateState:updater.snapshot()}));

test('verify before exposing restart; no automatic restart or repeated stage during progress',async () => {
  let downloads=0,starts=0;
  let finish!:()=>void;
  let notify!:(p:UpdateProgress)=>void;
  const app=createUpdater({...host,
    stage:async (target,progress) => {
      assert.equal(target,'0.7.1'); downloads++; notify=progress;
      if(downloads===1)await new Promise<void>(resolve=>{finish=resolve;});return acknowledged;
    },
    restart:async target=>{assert.equal(target,'0.7.1');starts++;return acknowledged;},
  });
  await app.check();
  const pending=app.download();
  await Promise.all([app.download(),app.check(),app.restart()]);
  assert.equal(downloads,1);
  notify({phase:'downloading',downloaded:2097152,total:10485760});
  assert.match(render(app),/20%/);
  assert.match(render(app),/role="status"/);
  notify({phase:'verifying',downloaded:10485760,total:10485760});
  assert.match(render(app,'en'),/Verif/);
  assert.doesNotMatch(render(app),/Khởi động lại để cập nhật/);
  finish();await pending;
  notify({phase:'downloading',downloaded:0,total:1});
  assert.equal(starts,0);
  assert.match(render(app),/Đã tải và xác minh/);
  assert.match(render(app),/Khởi động lại để cập nhật/);
  assert.match(render(app),/Để sau/);
  const blocked=renderToStaticMarkup(createElement(InstallTab,{lang:'en',env:null,updater:app,updateState:app.snapshot(),restartBlocked:true}));
  assert.match(blocked,/<button[^>]*disabled=""[^>]*>Restart to update/);
  app.later();
  assert.equal(starts,0);
  await Promise.all([app.restart(),app.restart()]);
  assert.equal(starts,1);
});

test('unknown byte length stays indeterminate; failed verify and rejected restart remain actionable', async () => {
  let fail=true;
  const app=createUpdater({...host,stage:async (_,progress)=>{
    progress({phase:'downloading',downloaded:123,total:null});
    if(fail)return {ok:false,message:'checksum mismatch',paths:[]};
    return acknowledged;
  },restart:async()=>{throw new Error('destination locked');}});
  await app.check();
  const pending=app.download();
  assert.match(render(app),/<progress(?![^>]*value=)/);
  await pending;
  assert.match(render(app),/checksum mismatch/);
  assert.match(render(app),/role="alert"/);
  assert.match(render(app),/update\.log/);
  assert.equal(app.snapshot().ready,false);
  fail=false;await app.download();await app.restart();
  assert.match(render(app,'en'),/destination locked/);
  assert.match(render(app,'en'),/Download/);
  assert.equal(app.snapshot().ready,false);
});

test('missing release verification metadata prevents download even when check says update available',async()=>{
  for(const patch of [{sha256:null},{sha256:'abcd'},{asset_size:0},{download_url:null},{has_update:false},{supported:false},{supported:undefined}]) {
    let calls=0;
    const app=createUpdater({...host,check:async()=>({...info,...patch}),stage:async()=>{calls++;return acknowledged;}});
    await app.check();await app.download();
    assert.equal(calls,0);
    assert.doesNotMatch(render(app),/Tải bản cập nhật/);
  }
});

test('official manual fallback remains available offline and on verification or preflight failures',async()=>{
  for (const check of [async()=>{throw Error('offline');},async()=>({...info,sha256:null}),async()=>({...info,release_url:'https://example.invalid/other'})]) {
    const app=createUpdater({...host,check,stage:async()=>{throw Error('blocked');}});
    await app.check();await app.download();
    const html=render(app,'en');
    assert.match(html,/github\.com\/devbaoo\/invora-print-studio\/releases\/latest/);
    assert.match(html,/invora-print-studio\.exe/);
    assert.doesNotMatch(html,/example.invalid/);
  }
});

test('failed startup acknowledgement does not block checking and launch status never reports success',async()=>{
  const app=createUpdater({...host,result:async()=>{throw Error('ack failure');}});
  await app.initialize();
  assert.match(render(app,'en'),/ack failure/);
  assert.match(render(app,'en'),/Download update/);
  assert.doesNotMatch(render(app,'en'),/Opened the new version/);
});

test('a release check that fails cannot leave a stale target available for download',async()=>{
  let offline=false;
  const app=createUpdater({...host,check:async()=>{if(offline)throw Error('offline');return info;}});
  await app.check();offline=true;await app.check();await app.download();
  assert.equal(app.snapshot().ready,false);
  assert.equal(app.snapshot().info,null);
  assert.match(render(app,'en'),/offline/);
});

test('launch result survives unavailable environment and offline checks, and consumes result once',async()=>{
  let reads=0;
  const app=createUpdater({...host,check:async()=>{throw new Error('offline');},result:async()=>{
    reads++;return {ok:false,version:'0.7.1',message:'rolled back',log_path:'C:\\Temp\\update.log'};
  }});
  await Promise.all([app.initialize(),app.initialize()]);
  assert.equal(reads,1);
  assert.match(render(app),/rolled back/);
  assert.match(render(app),/offline/);
  assert.match(render(app),/update\.log/);
});
