const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

function tv(userAgent = 'Android LocalMediaTV/7 LMSExo/1') {
  const events = [], messages = [], classes = new Set(), restarts = [];
  let receive;
  const port = {postMessage: data => messages.push(JSON.parse(data))};
  const context = {
    v: {browser:true}, navigator: {userAgent}, Event, setTimeout, clearTimeout,
    window: {addEventListener: (_, fn) => {receive = fn}},
    document: {
      createElement: () => ({dispatchEvent: e => events.push(e.type)}),
      body: {classList: {add: x => classes.add(x), remove: x => classes.delete(x)}}
    },
    pc:true, now:() => 46, start:(...args) => restarts.push(args)
  };
  vm.runInNewContext(fs.readFileSync(require.resolve('../Modules/NativePlayer.js'), 'utf8'), context);
  return {
    v:context.v, events, messages, classes, restarts,
    connect:() => receive({data:'LMSExo/1 PQ hevc',ports:[port]}),
    state:s => port.onmessage({data:JSON.stringify({id:1,ready:true,position:12000,duration:90000,
      buffered:20000,width:640,height:360,playing:true,paused:false,ended:false,...s})})
  };
}

test('older TV and browser keep their media element', () => {
  for (const ua of ['Chrome', 'Android LocalMediaTV/6']) assert.ok(tv(ua).v.browser);
});

test('playlist overlap detaches the old timeline only on supported TVs', () => {
  assert.equal(tv('Android LocalMediaTV/9 LMSExo/1').v.handoff, undefined);
  const {v, connect, state, events, messages} = tv('Android LocalMediaTV/10 LMSExo/1');
  connect();
  v.openNative({url:'/file?p=a',at:0}, 60);
  state({});
  v.handoff({left:1.75, single:false});
  assert.deepEqual(messages.at(-1), {action:'tail',id:1,ms:1750,single:false});
  state({ended:true});
  v.openNative({url:'/file?p=b',at:0}, 60);
  state({ended:true});
  state({id:messages.at(-1).id,position:500});
  assert.equal(v.currentTime, .5);
  assert.ok(!events.includes('ended'));
  v.handoff({left:2, single:true});
  assert.equal(messages.at(-1).single, true);
});

test('wake only signals the native app, without a destination or media URL', () => {
  const {v, connect, messages} = tv('Android LocalMediaTV/8 LMSExo/1');
  connect();
  v.wakeServer();
  assert.deepEqual(messages,[{id:0,action:'wake'}]);
});

test('native events drive timeline, buffer, remote and a single episode completion', () => {
  const {v, connect, state, events, messages, classes} = tv();
  v.openNative({url:'/file?p=a',at:12}, 60);
  connect();
  assert.ok(classes.has('nativePlayback'));
  assert.ok(v.supportsHdr({hdr:'PQ',video:'hevc'}));
  assert.ok(!v.supportsHdr({hdr:'HLG',video:'hevc'}));
  assert.equal(messages[0].ms,12000);
  state({}); state({});
  assert.equal(v.buffered.end(0)-v.currentTime,8);
  assert.equal(v.duration,90);
  v.pause(); v.currentTime=32;
  assert.equal(messages.at(-1).ms,32000);
  state({paused:true,playing:false,position:32000});
  v.play();
  state({ended:true,playing:false}); state({ended:true,playing:false});
  for (const name of ['loadedmetadata','playing','seeked','ended'])
    assert.equal(events.filter(x=>x===name).length,1);
  v.load();
  assert.deepEqual(messages.map(x=>x.action),['open','pause','seek','play','stop']);
  assert.equal(classes.size,0);
  state({error:true});
  assert.ok(!v.error);
});

test('stream seek starts at zero and suspended playback requests the absolute position', () => {
  const {v, connect, state, messages, restarts} = tv();
  connect();
  v.openNative({url:'/stream?p=a&t=46',at:0,paused:true},5);
  v.setTarget(30);
  assert.equal(messages[0].ms,0);
  assert.equal(messages[1].target,30);
  state({suspended:true});
  v.play();
  assert.deepEqual(restarts,[[true,46]]);
  v.openNative({url:'/stream?p=b&t=0',at:0},15);
  state({error:true});
  assert.ok(!v.error);
  state({id:2,error:true});
  assert.ok(v.error);
});
