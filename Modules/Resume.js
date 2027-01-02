(function(){
 var button=$('resume'),current=null,target=null,lastWrite=0,playing=false;
 var memory=Object.create(null),historyKey='local-media.watch.',lastKey='local-media.last';
 function folder(full){return full.slice(0,Math.max(0,full.lastIndexOf('/')))}
 function inDir(dir,name){return (dir?dir+'/':'')+name}
 function folderKey(dir){return lastKey+'/'+dir}
 function read(key){
  if(Object.prototype.hasOwnProperty.call(memory,key))return memory[key];
  try{return JSON.parse(localStorage.getItem(key))}catch(e){return null}
 }
 function write(key,value){
  try{
   if(value)localStorage.setItem(key,JSON.stringify(value));
   else localStorage.removeItem(key);
   delete memory[key];
  }catch(e){memory[key]=value}
 }
 function valid(mark){
  return mark&&typeof mark.file==='string'&&typeof mark.stamp==='string'&&
   typeof mark.time==='number'&&mark.time>=0&&mark.time<=864000;
 }
 function matches(mark,entry){
  return valid(mark)&&entry&&mark.size===entry.size&&mark.stamp===entry.stamp;
 }
 function progress(full,entry){
  var key=historyKey+full,mark=read(key);
  if(!mark)return null;
  if(mark.file===full&&matches(mark,entry))return mark;
  write(key,null);return null;
 }
 function bookmark(mark){
  write(lastKey,mark);
  var dir=folder(file);
  if(dir)write(folderKey(dir),mark);
 }
 // Keep the 0.2.3 bookmark, including a video in a nested folder.
 var previous=read(lastKey);
 if(valid(previous)&&previous.time>0&&!read(historyKey+previous.file)){
  write(historyKey+previous.file,previous);
  var oldDir=folder(previous.file);
  if(oldDir&&!read(folderKey(oldDir)))write(folderKey(oldDir),previous);
 }
 function record(time,done){
  var total=duration||(!pc&&isFinite(v.duration)?v.duration:0);
  var mark={file:file,time:time,total:total,done:done,stamp:current.stamp,size:current.size};
  // A playlist has its own cursor. Replaying a completed item must not
  // immediately make it unwatched when repeat-one starts the next pass.
  var old=!done&&emit('queueActive')&&progress(file,current);
  if(!old||!old.done)write(historyKey+file,mark);
  return mark;
 }
 function save(){
  if(!file||!current||!playing||v.ended||v.error||loadingAt!==null||v.seeking)return;
  var at=now();
  if(!isFinite(at)||at<=0||at>864000)return;
  lastWrite=Date.now();
  bookmark(record(at,false));
 }
 function finished(next){
  if(!current)return;
  playing=false;
  record(0,true);
  if(!next){bookmark(null);return}
  var full=inDir(folder(file),next.name),mark=progress(full,next);
  bookmark(mark&&!mark.done?mark:{file:full,time:0,stamp:next.stamp,size:next.size});
 }
 window.savePlayback=save;
 v.addEventListener('playing',function(){playing=true;save()});
 v.addEventListener('timeupdate',function(){if(Date.now()-lastWrite>=3000)save()});
 v.addEventListener('pause',save);
 v.addEventListener('seeked',save);
 window.addEventListener('pagehide',save);
 document.addEventListener('visibilitychange',function(){if(document.hidden)save()});

 function showTarget(mark,entry){
  target=mark;button.hidden=!target;
  if(!mark)return;
  button.entry=entry;
  $('resumeAction').textContent=mark.time?'▶ Продолжить':'▶ Следующая серия';
  movieLabel($('resumeName'),mark.file,entry);
  $('resumeTime').textContent=mark.time?clock(mark.time):'';
 }
 function decorate(card,mark,here){
  var art=card.firstChild,details=card.lastChild.lastChild;
  var old=art.querySelector('.watch');
  if(old)old.remove();
  details.textContent=subtitle(card.entry);
  details.className='';
  if(!mark&&!here)return;
  var badge=document.createElement('span');
  badge.className='watch';
  if(mark&&mark.done){
   badge.className+=' watched';badge.textContent='✓';
   details.textContent='Просмотрено · '+details.textContent;
  }else if(mark&&mark.time){
   if(here)badge.innerHTML='<em>Вы здесь</em>';
   details.textContent=clock(mark.time)+(mark.total?' / '+clock(mark.total):'');
   details.className='watchTime';
   if(mark.total){
    var bar=document.createElement('i');
    badge.className+=' partial';
    bar.style.width=Math.max(0,Math.min(100,100*mark.time/mark.total))+'%';
    badge.appendChild(bar);
   }
  }else if(here)badge.innerHTML='<em>Следующая</em>';
  art.appendChild(badge);
 }
 var done=0;
 function render(focus,start){
  var key=path?folderKey(path):lastKey,mark=read(key);
  if(path&&path!==continuing){
   var latest=read(lastKey);
   if(valid(latest)&&latest.file.indexOf(path+'/')===0){key=lastKey;mark=latest}
  }
  var cards=$('videos').children,match=null,id=request,first=document.activeElement;
  if(!valid(mark))mark=null;
  if(!start){done=0;showTarget(null)}
  for(var i=start||0;i<cards.length;i++){
   var card=cards[i],entry=card.entry,full=card.full;
   var stored=progress(full,entry),here=mark&&mark.file===full&&matches(mark,entry);
   card.mark=stored;
   if(here)match=card;
   if(stored&&stored.done)done++;
   if(stored||here||card.watchedBefore)decorate(card,stored,here);
   card.watchedBefore=!!(stored||here);
  }
  $('nv').textContent=done?'✓ '+done+' / '+cards.length:cards.length;
  $('nv').title='Просмотрено '+done+' из '+cards.length;
  if(!mark||start)return;
  function verify(entry){
   if(request!==id||!player.hidden)return;
   if(!matches(mark,entry)){write(key,null);return}
   showTarget(mark,entry);
   if(focus&&document.activeElement===first){
    if(match)lastCard=match;
    if(button.offsetWidth)focusCard(button);
   }
  }
  if(match||folder(mark.file)===path)verify(match&&match.entry);
  else if(key===lastKey){
   fetch(api('entry',mark.file)).then(function(r){
    if(r.status===404)verify(null);
    else if(r.ok)return r.json().then(verify);
   }).catch(function(){});
  }
 }
 function bookmarks(result){
  var keys=Object.keys(memory);
  try{keys=keys.concat(Object.keys(localStorage))}catch(e){}
  keys.forEach(function(key){
   if(key.indexOf(historyKey)!==0)return;
   var mark=read(key);
   if(valid(mark)&&mark.time&&!mark.done&&key===historyKey+mark.file)result[mark.file]=true;
  });
 }
 function toggleMark(card){
  var full=card.full,entry=card.entry,dir=folder(full);
  var done=!(card.mark&&card.mark.done);
  card.mark=done?{file:full,time:0,done:true,size:entry.size,stamp:entry.stamp}:null;
  write(historyKey+full,card.mark);
  [lastKey,folderKey(dir)].forEach(function(key){
   var mark=read(key);
   if(mark&&mark.file===full)write(key,null);
  });
  render(false);
 }
 button.onclick=function(){
  if(!target||button.hidden)return;
  var card=Array.prototype.find.call($('videos').children,function(b){return b.full===target.file});
  if(!card){
   // The bookmark may belong to a folder not loaded into the grid yet.
   card=addVideo(folder(target.file),button.entry,request,button);
   card.mark=target;
  }
  showDetails(card);
 };
 modules.push({
  bookmarks:bookmarks,mark:toggleMark,
  queueWatched:function(full){
   var mark=read(historyKey+full);
   return !!(mark&&mark.done&&mark.file===full);
  },
  watched:function(item){
   var mark=progress(item.full,item.entry);
   return !!(mark&&mark.done);
  },
  unfinished:function(item){
   var mark=progress(item.full,item.entry);
   return !!(mark&&mark.time&&!mark.done);
  },
  listed:function(data){render(data.initial,data.start)},returned:function(){render(false)},
  open:function(entry){current=entry;playing=false;lastWrite=0},
  finished:finished,
  close:function(){save();current=null;playing=false}
 });
})();
