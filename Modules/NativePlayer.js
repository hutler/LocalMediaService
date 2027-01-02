// The TV supplies a private port to the top-level page. Browsers and older APKs
// keep the HTML video element and its normal source selection.
(function(){
 if(!/ LocalMediaTV\/\d+ LMSExo\/1\b/.test(navigator.userAgent))return;
 var port,caps=[],id=0,pendingOpen,timeout;
 var position=0,end=0,ready=false,playing=false,waiting=false,suspended=false;
 v=document.createElement('span');
 v.paused=true;
 v.native=true;
 v.supportsHdr=function(info){return caps.indexOf(info.hdr)>=0&&caps.indexOf(info.video)>=0};
 v.buffered={length:1,start:function(){return 0},end:function(){return end}};
 function fire(type){v.dispatchEvent(new Event(type))}
 function send(action,params){
  var cmd=params||{};
  cmd.id=id;cmd.action=action;
  if(port)port.postMessage(JSON.stringify(cmd));
  else if(action==='open')pendingOpen=cmd;
 }
 v.wakeServer=function(){if(port)send('wake')};
 function state(event){
  var s=JSON.parse(event.data);
  if(s.id!==id||v.error)return;
  if(s.error){v.error=true;fire('error');return}
  if(s.suspended){suspended=true;return}
  var wasPaused=v.paused,wasEnded=v.ended;
  v.paused=s.paused||s.ended;
  v.ended=s.ended;
  position=s.position/1000;end=s.buffered/1000;
  v.duration=s.duration/1000;
  v.videoWidth=s.width;v.videoHeight=s.height;
  if(!ready&&(s.ready||s.ended)){
   ready=true;fire('loadedmetadata');fire('loadeddata');
  }
  if(v.seeking&&s.ready){v.seeking=false;fire('seeked')}
  if(s.waiting&&!waiting)fire('waiting');
  if(s.playing&&!playing)fire('playing');
  waiting=s.waiting;playing=s.playing;
  if(v.paused&&!wasPaused)fire('pause');
  if(ready)fire('timeupdate');
  if(s.ended&&!wasEnded)fire('ended');
 }
 window.addEventListener('message',function(e){
  if(port||typeof e.data!=='string'||!/^LMSExo\/1( |$)/.test(e.data)||!e.ports.length)return;
  caps=e.data.split(' ');
  port=e.ports[0];port.onmessage=state;
  clearTimeout(timeout);
  if(pendingOpen){send('open',pendingOpen);pendingOpen=null}
 });
 Object.defineProperty(v,'currentTime',{
  get:function(){return position},
  set:function(t){
   if(suspended){start(pc,t,true);return}
   position=t;v.seeking=true;send('seek',{ms:Math.round(t*1000)});
  }
 });
 v.openNative=function(data,target){
  ++id;
  ready=playing=waiting=suspended=v.ended=v.error=v.seeking=false;
  position=data.at;end=v.videoWidth=v.videoHeight=v.duration=0;
  v.paused=!!data.paused;
  document.body.classList.add('nativePlayback');
  send('open',{url:data.url,ms:Math.round(position*1000),paused:v.paused,target:target});
  if(!port){
   clearTimeout(timeout);
   timeout=setTimeout(function(){
    pendingOpen=null;v.error=v.paused=true;
    $('notice').textContent='Нет связи с плеером. Перезапустите приложение.';
   },5000);
  }
 };
 if(+navigator.userAgent.match(/ LocalMediaTV\/(\d+)/)[1]>=10){
  v.handoff=function(mix){
   clearTimeout(timeout);pendingOpen=null;
   send('tail',{ms:Math.round(mix.left*1000),single:mix.single});++id;
  };
 }
 v.setTarget=function(target){send('buffer',{target:target})};
 v.play=function(){
  if(suspended||v.error){start(pc,now());return}
  if(v.paused){v.paused=false;send('play')}
 };
 v.pause=function(){
  if(!v.paused){v.paused=true;send('pause');fire('pause')}
 };
 v.load=function(){
  clearTimeout(timeout);pendingOpen=null;
  send('stop');++id;
  document.body.classList.remove('nativePlayback');
 };
})();
