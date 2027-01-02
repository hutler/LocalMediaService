const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

function client() {
  let now = 100000, online = true, wakes = 0;
  const timers = new Map(), requests = [], events = {}, modules = [];
  const listen = (key, fn) => {events[key] = fn};
  const context = {
    player:{hidden:true}, modules, onMedia:listen,
    v:{addEventListener:listen,wakeServer(){wakes++}},
    document:{hidden:false,body:{appendChild(){}},addEventListener:listen,
      createElement:()=>({setAttribute(){},style:{}})},
    Date:{now:()=>now}, window:{addEventListener:listen},
    setTimeout(fn,ms){timers.set(fn,now+ms);return fn},
    clearTimeout(fn){timers.delete(fn)},
    async fetch(path,opts){
      assert.equal(path,'/awake');
      requests.push(opts.headers);
      if(!online)throw Error('offline');
      return {ok:true};
    }
  };
  vm.runInNewContext(fs.readFileSync(require.resolve('../Modules/Activity.js'),'utf8'),context);
  return {api:context.window.mediaActivity,events,requests,player:context.player,
    online(value){online=value},wakes:()=>wakes,
    async advance(ms){
      now+=ms;
      for(const [fn,time] of timers)if(time<=now){timers.delete(fn);fn()}
      await new Promise(resolve=>setImmediate(resolve));
    }};
}

test('idle catalog does not renew, user input renews and playback releases',async()=>{
  const c=client();
  assert.equal(await c.api.wait(),true);
  c.api.key('ArrowRight');
  await c.advance(200000);
  assert.equal(c.requests.length,1);
  c.api.key('Enter');
  await c.api.wait();
  assert.equal(c.requests.length,2);
  c.player.hidden=false;
  c.events.playing();
  c.api.key('ArrowRight');
  assert.equal(c.requests.length,3);
  assert.equal(c.requests[2]['X-LocalMedia-End'],'1');
  assert.equal(c.requests[2]['X-LocalMedia-Activity'],c.requests[0]['X-LocalMedia-Activity']);
});

test('one wake for concurrent attempts, recovery even after a recent success',async()=>{
  const c=client();
  await c.api.wait();
  c.online(false);
  const a=c.api.ensure(true);
  assert.equal(a,c.api.ensure(true));
  await c.advance(0);
  assert.equal(c.wakes(),1);
  c.online(true);
  await c.advance(2000);
  assert.equal(await a,true);
  assert.equal(c.requests.length,3);
});

test('back, hiding the TV app and timeout stop retries',async()=>{
  for(const stop of ['back','hide','timeout']){
    const c=client();
    await c.api.wait();
    c.online(false);
    const attempt=c.api.ensure(true);
    await c.advance(0);
    if(stop==='back')c.api.key('Back');
    if(stop==='hide')c.api.visible(false);
    await c.advance(47000);
    assert.equal(await attempt,false);
    const count=c.requests.length;
    await c.advance(50000);
    assert.equal(c.requests.length,count);
    assert.equal(c.wakes(),1);
  }
});
