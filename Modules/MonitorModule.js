(function(){
 var profile={},sid='',timerId,source='',stalls=0,playing=false,serial=0;
 var job=null,nativeOnly=false;
 var mime='video/mp4; codecs="avc1.640028,mp4a.40.2"';
 // The picker edits a draft. Commit only on playback, and carry the choice
 // through seeks, track changes and automatic episode advances.
 var heights=[null,0,720,1080,2160],choice=0,override=null;
 var quality=$('quality'),menu=$('qualities'),actions=quality.parentNode,presets=$('presets');
 function label(h){return h===2160?'До 4K':h?'До '+h+'p':'Авто'}
 function pick(index){
  choice=(index+heights.length)%heights.length;
  $('qualityValue').textContent=choice?label(heights[choice]):'Как на сервере';
  Array.prototype.forEach.call(presets.children,function(button,i){
   button.setAttribute('aria-pressed',String(i===choice));
  });
 }
 function hidePresets(){
  menu.hidden=true;actions.hidden=false;quality.setAttribute('aria-expanded','false');
 }
 heights.forEach(function(h,i){
  var b=document.createElement('button');
  b.textContent=i?label(h):'Как на сервере';
  b.onclick=function(){pick(i);hidePresets();focusCard($('watch'))};
  presets.appendChild(b);
 });
 quality.onclick=function(){
  quality.setAttribute('aria-expanded','true');
  actions.hidden=true;menu.hidden=false;focusCard(presets.children[choice]);
 };
 function release(){
  if(!job)return;
  var old=job;job=null;
  old.abort.abort();clearTimeout(old.timer);URL.revokeObjectURL(old.url);
 }
 function fallback(){
  if(!job)return false;
  var at=now(),paused=v.paused&&!v.error;
  nativeOnly=true;release();start(true,at,paused);return true;
 }
 // Append fragmented MP4 incrementally. Native playback remains available on older TVs.
 function attach(data){
  release();
  if(!pc||nativeOnly||!window.MediaSource||!window.AbortController||!window.ReadableStream||
     !MediaSource.isTypeSupported||!MediaSource.isTypeSupported(mime))return false;
  var ms=new MediaSource(),state={abort:new AbortController(),url:URL.createObjectURL(ms)};
  job=state;
  function fail(){if(job===state)fallback()}
  ms.addEventListener('sourceopen',function(){
   if(job!==state||state.opened)return;
   state.opened=true;
   var sink,reader;
   try{sink=ms.addSourceBuffer(mime)}catch(e){fail();return}
   function pump(){
    if(job!==state||sink.updating||ms.readyState!=='open')return;
    if(buffered()>=(profile.target||profile.buffer||15)){
     state.timer=setTimeout(pump,180);return;
    }
    if(v.currentTime>12&&sink.buffered.length&&sink.buffered.start(0)<v.currentTime-10){
     sink.remove(0,v.currentTime-5);return;
    }
    reader.read().then(function(part){
     if(job!==state)return;
     if(part.done){ms.endOfStream();return}
     sink.appendBuffer(part.value);
    }).catch(fail);
   }
   sink.addEventListener('error',fail);
   sink.addEventListener('updateend',pump);
   fetch(data.url,{signal:state.abort.signal}).then(function(res){
    if(job!==state)return;
    if(!res.ok||!res.body)throw Error();
    reader=res.body.getReader();pump();
   }).catch(fail);
  });
  v.src=state.url;return true;
 }
 function id(){return Date.now().toString(36)+Math.random().toString(36).slice(2)}
 function buffered(){
  var t=v.currentTime;
  for(var i=0;i<v.buffered.length;i++)
   if(v.buffered.start(i)<=t+.25&&v.buffered.end(i)>t)return v.buffered.end(i)-t;
  return 0;
 }
 function report(end){
  if(!sid||!file)return;
  var session=sid,seq=++serial;
  var data={id:sid,name:$('filename').textContent,position:now(),duration:duration||0,
   buffered:buffered(),paused:v.paused||v.ended||!!v.error,pc:pc,input:source,output:v.videoWidth?
    (pc?'H.264 ':'')+v.videoWidth+'×'+v.videoHeight:'…',stalls:stalls,end:!!end};
  fetch('/pulse',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)})
   .then(function(r){if(r.ok&&!end)return r.json()})
   .then(function(next){
    if(!next||sid!==session||seq!==serial||!file)return;
    var change=profile.height!==next.height;profile=next;
    if(change&&ff&&override===null)start(pc||!!next.height,now(),v.paused);
   }).catch(function(){});
 }
 v.addEventListener('playing',function(){playing=true;report(false)});
 v.addEventListener('pause',function(){report(false)});
 v.addEventListener('waiting',function(){
  if(playing&&!v.seeking&&!v.paused){stalls++;playing=false}
 });
 modules.push({
  catalog:function(config){profile=config.MonitorModule||{}},
  details:function(){
   quality.hidden=!ff;pick(0);
  },
  detailsKey:function(key){
   if(!menu.hidden&&key==='Back'){hidePresets();focusCard(quality);return true}
   if(document.activeElement===quality&&(key==='ArrowLeft'||key==='ArrowRight')){
    pick(choice+(key==='ArrowLeft'?-1:1));return true;
   }
  },
  dismissDetails:hidePresets,
  chooseQuality:function(){override=ff?heights[choice]:null},
  endSession:function(){override=null},
  open:function(){
   source='';stalls=0;nativeOnly=false;sid=id();timerId=setInterval(function(){report(false)},1000);
  },
  prepare:function(opts){
   playing=false;
   opts.query+='&sid='+sid;
   var height=override===null?profile.height:override;
   if(override!==null)opts.query+='&height='+override;
   if(ff&&height){
    opts.locked=opts.pc=true;
    opts.mode=label(height);
   }
  },
  started:function(){report(false)},
  source:attach,error:fallback,
  metadata:function(info){source=(info.video.toUpperCase()+' '+info.size).trim()},
  close:function(){release();clearInterval(timerId);report(true);sid=''}
 });
})();
