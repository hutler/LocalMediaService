const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const context = {Math:Object.create(Math)};
vm.runInNewContext(fs.readFileSync(require.resolve('../Modules/Queue.js'),'utf8'),context);
const Q = context.PlaylistQueue;
const folders=[
  ['Clips',[{name:'2.mp4',stamp:'999'},{name:'10.mp4',stamp:'1000'}]],
  ['Clips/More',[{name:'2.mp4',stamp:'998'}]]
];
const all=['Clips/2.mp4','Clips/10.mp4','Clips/More/2.mp4'];
function collect(q,preserve=false){
  return Array.from(Q.build(q,folders,()=>{},item=>item.full===all[2],preserve));
}

test('server order, reversed, newest and oldest work across folders',()=>{
  const q=Q.defaults('Clips');
  assert.deepEqual(collect(q),all);
  q.order='reverse';
  assert.deepEqual(collect(q),all.slice().reverse());
  q.order='new';
  assert.deepEqual(collect(q),[all[1],all[0],all[2]]);
  q.order='old';
  assert.deepEqual(collect(q),[all[2],all[0],all[1]]);
  q.watched=false;q.excluded=[all[1]];
  assert.deepEqual(collect(q),[all[0]]);
});

test('manual refresh keeps order and exclusions, removes missing items, appends additions',()=>{
  const q=Q.defaults('Clips');
  q.items=[all[0],all[1],'missing.mkv'];
  Q.move(q,1,0);
  assert.equal(q.order,'custom');
  assert.deepEqual(collect(q,true),[all[1],all[0],all[2]]);
  q.excluded=[all[0]];
  assert.deepEqual(collect(q,true),[all[1],all[2]]);
});

test('shuffle visits each path once, survives reload and wraps only when requested',()=>{
  const q=Q.defaults('Clips');
  q.order='shuffle';q.items=collect(q);
  assert.deepEqual(q.items.slice().sort(),all.slice().sort());
  assert.deepEqual(collect(JSON.parse(JSON.stringify(q)),true),q.items);
  const c=Q.begin(q,2);
  assert.equal(Q.step(q,c,1,true),null);
  q.repeat='all';
  assert.equal(Q.step(q,c,1,true).index,0);
  assert.equal(Q.step(q,Q.begin(q),-1,false).index,2);
  q.repeat='one';
  assert.equal(Q.step(q,c,1,true).index,2);
  assert.equal(Q.step(q,c,-1,false).index,1);
});

test('random draws can repeat, previous retraces actual playback and the pass is finite',()=>{
  const q=Q.defaults('Clips');
  q.items=all;q.order='random';
  context.Math.random=()=>0.5;
  let c=Q.begin(q,0);
  c=Q.step(q,c,1,true);
  assert.equal(c.index,1);
  c=Q.step(q,c,1,true);
  assert.equal(c.index,1);
  assert.equal(Q.step(q,c,1,true),null);
  c=JSON.parse(JSON.stringify(c));
  assert.equal(Q.step(q,Q.step(q,c,-1),-1).index,0);
  q.repeat='all';
  assert.equal(Q.step(q,c,1,true).past.length,0);
});
