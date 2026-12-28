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
