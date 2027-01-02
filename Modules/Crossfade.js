// The new clip runs through the ordinary metadata, tracks and quality pipeline.
// Only the tail is detached from the controls, history and completion handlers.
(function(){
 var tail=null,timer=0,level=1;
 function finish(){
  clearTimeout(timer);
  if(!tail)return;
  var old=tail;tail=null;
  old.pause();old.removeAttribute('src');old.load();old.remove();
  v.style.opacity='';v.volume=level;
 }
 function browser(mix){
  var old=v,fresh=document.createElement('video');
  fresh.setAttribute('playsinline','');
  level=old.volume;fresh.muted=old.muted;fresh.volume=0;
  mediaListeners.forEach(function(pair){
   old.removeEventListener(pair[0],pair[1]);
   fresh.addEventListener(pair[0],pair[1]);
  });
  ['onclick','onended','onerror','onloadeddata','onpause','onplaying','ontimeupdate','onwaiting'].forEach(function(prop){
   fresh[prop]=old[prop];old[prop]=null;
  });
  old.onloadedmetadata=null;
  fresh.style.opacity='0';old.removeAttribute('id');old.style.pointerEvents='none';
  fresh.id='video';old.after(fresh);v=fresh;tail=old;
  var deadline=performance.now()+mix.left*1000,start=0;
  function tick(){
   if(tail!==old)return;
   var now=performance.now(),left=Math.max(0,deadline-now);
   if(v.error||now>deadline+5000){finish();return}
   if(!start&&!v.paused&&v.readyState>=2&&v.currentTime>0)start=now;
   var t=start?Math.min(1,(now-start)/Math.max(250,deadline-start)):0;
   var out=Math.min(1-t,left/350);
   old.volume=level*Math.max(0,out);
   if(!start||start>deadline-350)old.style.opacity=String(Math.min(1,left/350));
   v.style.opacity=String(t);v.volume=level*t;
   if(t>=1)finish();else timer=setTimeout(tick,16);
  }
  tick();
 }
 onMedia('pause',finish);
 onMedia('seeking',finish);
 window.addEventListener('pagehide',finish);
 modules.push({
  handoff:function(mix){
   if(v.native)v.handoff(mix);else browser(mix);
   return true;
  },
  close:finish
 });
})();
