(function(){
 var profile={},sid='',timerId,source='',stalls=0,playing=false,serial=0;
 var job=null,nativeOnly=false,copying=false,sourceRange=null;
 var mime='video/mp4; codecs="avc1.640028,mp4a.40.2"';
 // The picker edits a draft. Commit only on playback, and carry the choice
 // through seeks, track changes and automatic episode advances.
 var heights=[null,0,720,1080,2160],override;
 var buffer=null,target=15;
 var quality=$('quality');
 function label(h){return h===2160?'До 4K':h?'До '+h+'p':'Авто'}
 var labels=heights.map(function(h){return h===null?'Как на сервере':label(h)});
 emit('qualityOptions',{heights:heights,labels:labels});
 function defaultChoice(){
  var preset={height:null};
  emit('defaultQuality',preset);
  return Math.max(0,heights.indexOf(preset.height));
 }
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
  copying=!!data.copy;
  if(v.native){v.openNative(data,pc?target:60);return true}
  if(!pc||copying||nativeOnly||!window.MediaSource||!window.AbortController||!window.ReadableStream||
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
    if(buffered()>=target){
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
 // Report the selected stream, not the HDR preference or the TV panel mode.
 function streamRange(){
  if(v.error||loadingAt!==null)return null;
  if(pc&&!copying)return sourceRange==='PQ'||sourceRange==='HLG'?'HDR_TO_SDR':'SDR';
  return sourceRange;
 }
 function report(end){
  if(!sid||!file)return;
  var session=sid,seq=++serial;
  var data={id:sid,name:$('filename').textContent,position:now(),duration:duration||0,
   buffered:buffered(),paused:v.paused||v.ended||!!v.error,pc:pc,range:streamRange(),input:source,output:v.videoWidth?
    (copying?'HEVC ':pc?'H.264 ':'')+v.videoWidth+'×'+v.videoHeight:'…',stalls:stalls,end:!!end};
  if(pc&&buffer!==null)data.buffer=buffer;
  if(v.native)data.exo=true;
  fetch('/pulse',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)})
   .then(function(r){if(r.ok&&!end)return r.json()})
   .then(function(next){
    if(!next||sid!==session||seq!==serial||!file)return;
    var change=profile.height!==next.height;profile=next;
    if(data.pc&&target!==next.target){
     target=next.target;
     if(v.native&&pc)v.setTarget(target);
    }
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
   quality.hidden=!ff;
   if(ff)configureSetting(quality,'Качество видео','Для этого просмотра и следующих серий',labels,defaultChoice());
  },
  startOptions:function(){override=ff?heights[quality.choice]:null},
  endSession:function(){override=undefined},
  open:function(){
   // History can reopen a movie without going through the details picker.
   if(override===undefined)override=ff?heights[defaultChoice()]:null;
   var preset={buffer:null};
   emit('defaultBuffer',preset);
   buffer=preset.buffer;
   // Start with the requested size before the first heartbeat returns.
   target=(buffer===null?profile.buffer:buffer)||15;
   source='';sourceRange=null;copying=false;
   stalls=0;nativeOnly=false;sid=id();timerId=setInterval(function(){report(false)},1000);
  },
  prepare:function(opts){
   playing=false;
   opts.query+='&sid='+sid;
   var height=override===null?profile.height:override;
    opts.height=height;
   if(override!==null)opts.query+='&height='+override;
   if(ff&&height){
    opts.locked=opts.pc=true;
    opts.mode=label(height);
   }
  },
  started:function(){report(false)},
  source:attach,error:fallback,
  metadata:function(info){
   sourceRange=info.hdr||(info.video?'SDR':null);
   source=(info.video.toUpperCase()+' '+info.size+(info.hdr?' HDR '+info.hdr:'')).trim();
  },
  close:function(){release();clearInterval(timerId);report(true);sid=''}
 });
})();
