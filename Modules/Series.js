// Episode keys are shared by the catalog, the next-episode prompt and audio preferences.
function episode(name){
 var stem=name.replace(/\.[^.]+$/,'').toLowerCase().replace(/[._()[\]–—-]+/g,' ').replace(/\s+/g,' ').trim();
 if(/(?:^| )(?:sample|trailer|тизер|трейлер|бонус|extras?)(?: |$)/.test(stem))return null;
 var m=stem.match(/^(.*?)(?:s|season |сезон )(\d{1,3}) *(?:e|ep|episode|серия) *(\d{1,4})(?!\d)/)||
       stem.match(/^(.*?)(\d{1,2}) *[xх] *(\d{1,3})(?: |$)/);
 if(m)return {show:m[1].trim(),season:+m[2],number:+m[3]};
 m=stem.match(/^(.*?)(?:^| )(?:серия|эпизод|episode|ep|e) *(\d{1,4})(?: |$)/)||
   stem.match(/^(.*?)(?:^| )(\d{1,4}) *(?:серия|эпизод)(?: |$)/)||
   stem.match(/^()(\d{1,3})(?: |$)/)||
   stem.match(/^(.+?) (\d{1,3})$/);
 return m?{show:m[1].trim(),season:0,number:+m[2]}:null;
}
function seriesKey(full){
 var split=full.lastIndexOf('/'),dir=full.slice(0,split+1),ep=episode(full.slice(split+1));
 // Number-only episodes share a folder key. Standalone movies keep their own path.
 return JSON.stringify(ep?[dir,ep.show]:[full]);
}
(function(){
 var box=document.createElement('div'),title=document.createElement('div'),go=document.createElement('button'),cancel=document.createElement('button');
 box.id='upNext';box.hidden=true;box.setAttribute('role','dialog');box.setAttribute('aria-label','Следующая серия');
 title.className='name';go.className=cancel.className='pill';cancel.textContent='Отмена';
 box.appendChild(title);box.appendChild(go);box.appendChild(cancel);player.appendChild(box);
 var catalog=[],next=null,tick=null,dir='';
 function compare(a,b){return a.season-b.season||a.number-b.number}
 function sort(entries){
  var groups=Object.create(null);
  entries.forEach(function(entry,i){
   var ep=entry.size!==null&&episode(entry.name);
   if(!ep)return;
   var group=groups[ep.show]||(groups[ep.show]={slots:[],items:[]});
   group.slots.push(i);group.items.push({entry:entry,ep:ep});
  });
  Object.keys(groups).forEach(function(key){
   var g=groups[key];
   g.items.sort(function(a,b){return compare(a.ep,b.ep)});
   g.slots.forEach(function(slot,i){entries[slot]=g.items[i].entry});
  });
 }
 function findNext(entries,current){
  var best=null;
  entries.forEach(function(entry){
   var ep=entry.size!==null&&episode(entry.name);
   if(!ep||ep.show!==current.show||compare(ep,current)<=0)return;
   if(!best||compare(ep,best)<0){next=entry;best=ep}
  });
 }
 function opened(){
  var split=file.lastIndexOf('/'),ep=episode(file.slice(split+1)),id=active;
  next=null;dir=split<0?'':file.slice(0,split);
  if(!ep||emit('queueActive'))return;
  if(path===dir&&path!==continuing)findNext(catalog,ep);
  else fetchJson('list',dir).then(function(data){
   if(id===active)findNext(data.entries,ep);
  }).catch(function(){});
 }
 function dismiss(){
  clearInterval(tick);tick=null;box.hidden=true;
 }
 function advance(){
  if(!next||box.hidden)return;
  var entry=next,full=(dir?dir+'/':'')+entry.name,button=lastButton;
  var videos=$('videos').children;
  for(var i=0;i<videos.length;i++)if(videos[i].full===full){button=videos[i];break}
  selected[path]=full;
  stopMovie();
  history.replaceState({movie:full,dir:path},'','#play');
  openMovie(full,entry.name,button,0,entry);
 }
 function promptNext(){
  if(!next||!box.hidden||emit('busy'))return;
  var seconds=5;
  movieLabel(title,(dir?dir+'/':'')+next.name,next,'Далее · ');
  function refresh(){go.textContent='Смотреть · '+seconds+' с'}
  box.hidden=false;go.focus();show();
  if(emit('manualAdvance')){stopCountdown();return}
  refresh();
  tick=setInterval(function(){if(--seconds<=0)advance();else refresh()},1000);
 }
 function stopCountdown(){clearInterval(tick);tick=null;go.textContent='Смотреть'}
 go.onclick=advance;
 cancel.onclick=function(){dismiss();$('play').focus();show()};
 cancel.onfocus=stopCountdown;
 v.addEventListener('ended',function(){
  // Truncated streams should neither advance nor count as watched.
  if(!file||v.error||loadingAt!==null||(duration&&now()+2<duration))return;
  if(emit('queueEnded'))return;
  emit('finished',next);
  promptNext();
 });
 v.addEventListener('playing',dismiss);
 modules.push({
  sort:sort,listed:function(data){if(data.root)catalog=data.entries},
  open:opened,close:function(){dismiss();next=null},
  busy:function(){return !box.hidden},
  key:function(key){
   if(box.hidden)return false;
   if(key==='Back'||key==='MediaStop')cancel.click();
   else if(key==='Enter'){if(document.activeElement===cancel)cancel.click();else advance()}
   else if(key==='ArrowRight'||key==='ArrowDown')cancel.focus();
   else if(key==='ArrowLeft'||key==='ArrowUp')go.focus();
   else if(key==='MediaPlay'||key==='MediaPlayPause')advance();
   return true;
  }
 });
})();
