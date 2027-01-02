// node --test tests/hdr.cjs
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

function player(mode, display = true, decoder = true) {
  const starts = [];
  const context = {
    file: 'movie.mp4', modules: [],
    window: {matchMedia: () => ({matches: display})},
    v: {canPlayType: () => decoder ? 'probably' : '', paused: false},
    now: () => 37,
    emit: (_, preset) => {preset.mode = mode},
    start: (...args) => starts.push(args)
  };
  vm.runInNewContext(fs.readFileSync(require.resolve('../Modules/Hdr.js'), 'utf8'), context);
  const mod = context.modules[0];
  mod.open();
  mod.metadata({hdr:'PQ',video:'hevc',audio:'aac'});
  const prepare = opts => {
    const request = {pc:true,query:'',...opts};
    mod.prepare(request);
    return request;
  };
  return {context, mod, starts, prepare};
}

test('auto requires both HDR and a decoder and honors output limits', () => {
  assert.equal(player('auto').prepare().pc, false);
  assert.equal(player('auto', false).prepare().mode, 'HDR → SDR');
  assert.equal(player('auto', true, false).prepare().mode, 'HDR → SDR');
  assert.equal(player('auto').prepare({height:720}).mode, 'HDR → SDR');
  assert.equal(player('sdr').prepare().mode, 'HDR → SDR');
});

test('TV uses native HDR capabilities and preserves pause on decoder failure', () => {
  const {context, mod, starts, prepare} = player('auto', false);
  context.v = {native:true, paused:true, error:true, supportsHdr: info => info.hdr === 'PQ'};
  assert.equal(prepare().pc, false);
  assert.equal(mod.error(), true);
  assert.deepEqual(starts, [[true,37,true]]);
  assert.equal(prepare().mode, 'HDR → SDR');
});

test('original can remux HEVC for sound but bitmap overlays require SDR', () => {
  const {context, prepare} = player('original', false);
  assert.equal(prepare({height:720}).pc, false);
  assert.equal(prepare({audioSelected:true}).copy, true);
  context.file = 'film.mkv';
  assert.equal(prepare().query, '&copy_hdr=true');
  assert.equal(prepare({overlay:true}).mode, 'HDR → SDR');
});

test('playback failure retries in SDR once at the same time and resets for the next file', () => {
  const {mod, starts, prepare} = player('original');
  assert.equal(prepare().pc, false);
  assert.equal(mod.error(), true);
  assert.deepEqual(starts, [[true,37,false]]);
  assert.equal(prepare().mode, 'HDR → SDR');
  assert.equal(mod.error(), undefined);
  mod.close();
  mod.open();
  mod.metadata({video:'h264',hdr:null});
  assert.deepEqual(prepare({pc:false}), {pc:false,query:''});
});

test('statistics follow the active stream, including remux, fallback and episode changes', () => {
  const v = {native:true, paused:true, buffered:{length:0}, videoWidth:1920, videoHeight:1080,
    addEventListener(){}, openNative(){}};
  let state;
  const ctx = {
    v, modules:[], onMedia(){}, file:'episode.mkv', ff:true, pc:false, duration:90, loadingAt:null,
    now:()=>12, emit(){}, $:()=>({}), setInterval(){}, clearInterval(){},
    fetch:(_,req)=>{state=JSON.parse(req.body);return Promise.resolve({ok:false})}
  };
  vm.runInNewContext(fs.readFileSync(require.resolve('../Modules/MonitorModule.js'),'utf8'),ctx);
  const monitor=ctx.modules[0];
  function report(pc,copy=false){
    ctx.pc=pc;
    monitor.source({copy});
    monitor.started();
    return state.range;
  }
  monitor.open();
  monitor.metadata({video:'hevc',size:'1920×1080',hdr:'PQ'});
  assert.equal(report(false),'PQ');
  assert.equal(report(true,true),'PQ');
  assert.equal(report(true),'HDR_TO_SDR');
  assert.ok(state.paused);
  ctx.loadingAt=12;
  assert.equal(report(false),null);
  ctx.loadingAt=null;
  monitor.close();
  monitor.open();
  assert.equal(report(false),null);
  monitor.metadata({video:'h264',size:'1280×720',hdr:null});
  assert.equal(report(false),'SDR');
  assert.equal(report(true),'SDR');
  monitor.metadata({video:'hevc',size:'1920×1080',hdr:'HLG'});
  assert.equal(report(false),'HLG');
});
