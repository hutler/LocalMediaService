(function(){
 if(!tvApp)return;
 var key='local-media.last', button=$('resume'), current=null, last=null, lastWrite=0;
 var playing=false, checked=false;
 try{
  var item=JSON.parse(localStorage.getItem(key));
  if(item&&typeof item.file==='string'&&typeof item.stamp==='string'&&
     typeof item.time==='number'&&item.time>0&&item.time<=864000)last=item;
 }catch(e){}

 function store(next){
  last=next;checked=true;
  try{
   if(next)localStorage.setItem(key,JSON.stringify(next));
   else localStorage.removeItem(key);
  }catch(e){}
 }
 function save(){
  if(!file||!current||!playing||v.ended||v.error||loadingAt!==null||v.seeking)return;
  var at=now();
  if(!isFinite(at)||at<=0||at>864000)return;
  lastWrite=Date.now();
  store({file:file,time:at,stamp:current.stamp,size:current.size});
 }
 window.savePlayback=save;
 v.addEventListener('playing',function(){playing=true;save()});
 v.addEventListener('timeupdate',function(){if(Date.now()-lastWrite>=3000)save()});
 v.addEventListener('pause',save);
 v.addEventListener('seeked',save);
 v.addEventListener('ended',function(){
  playing=false;
  if(file&&last&&last.file===file)store(null);
 });
 window.addEventListener('pagehide',save);
 document.addEventListener('visibilitychange',function(){if(document.hidden)save()});

 function render(){
  button.hidden=!!path||!last||!checked;
  if(button.hidden)return;
  var name=last.file.split('/').pop();
  button.entry={name:name,stamp:last.stamp,size:last.size};
  $('resumeName').textContent=name;
  $('resumeTime').textContent=clock(last.time);
 }
 function listed(data){
  if(path||!last)return;
  var mark=last, id=request, first=document.activeElement;
  checked=false;
  function verify(entry){
   if(request!==id||last!==mark||!player.hidden)return;
   if(!entry||entry.size!==mark.size||entry.stamp!==mark.stamp){store(null);return}
   checked=true;render();
   if(document.activeElement===first)focusCard(button);
  }
  if(mark.file.indexOf('/')<0){
   verify(data.entries.find(function(e){return e.name===mark.file}));
  }else{
   fetch(api('entry',mark.file)).then(function(r){
    if(r.status===404)verify(null);
    else if(r.ok)return r.json().then(verify);
   }).catch(function(){});
  }
 }
 button.onclick=function(){
  if(!last||button.hidden)return;
  history.pushState({movie:last.file,dir:''},'','#play');
  openMovie(last.file,button.entry.name,button,last.time);
 };
 modules.push({
  listed:listed,returned:render,
  open:function(entry){current=entry;playing=false;lastWrite=0},
  close:function(){save();current=null;playing=false}
 });
})();
