(function(){
 var info=null,mode='auto',original=false;
 function supported(){
  if(v.native)return v.supportsHdr(info);
  if(!window.matchMedia||!window.matchMedia('(video-dynamic-range: high)').matches)return false;
  var codec={hevc:'hvc1.2.4.L153.B0',av1:'av01.0.13M.10',vp9:'vp09.02.51.10'}[info.video];
  return !!(codec&&v.canPlayType('video/mp4; codecs="'+codec+'"'));
 }
 function change(next){
  mode=next;
  start(true,now(),v.paused&&(v.native||!v.error));
  return true;
 }
 modules.push({
  open:function(){
   var preset={mode:'auto'};emit('defaultHdr',preset);
   mode=preset.mode;info=null;original=false;
  },
  // Avoid starting the wrong pipeline while metadata is still in flight.
  waitForTracks:function(entry){return !entry.meta||!!entry.meta.hdr},
  metadata:function(data){info=data.hdr?data:null},
  prepare:function(opts){
   if(!info)return;
   var remux=opts.audioSelected||!/\.(mp4|m4v)$/i.test(file)||
    (info.audio&&info.audio!=='aac'&&info.audio!=='mp3');
   var canCopy=!opts.overlay&&(!remux||info.video==='hevc');
   original=canCopy&&(mode==='original'||(mode==='auto'&&!opts.height&&supported()));
   opts.locked=!canCopy;
   opts.pc=!original||!!remux;
   if(!original){opts.mode='HDR → SDR';return}
   opts.directLabel=opts.mode='Оригинал HDR';
   if(remux){opts.copy=true;opts.query+='&copy_hdr=true'}
  },
  switchVideoMode:function(){if(info)return change(original?'sdr':'original')},
  error:function(){if(original)return change('sdr')},
  close:function(){info=null;original=false}
 });
})();
