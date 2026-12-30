// A colon is not a valid catalog path component.
var continuing=':resume', dirs=Object.create(null), videos=$('videos'), panel=$('catalog');
var folderIcon='<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 19V5q0-1 1-1h5l2.5 3H20q1 0 1 1v11q0 1-1 1H4q-1 0-1-1Z"/></svg>';
var openedIcon='<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 19 2 6q0-2 2-2h5l2.5 3H19q1 0 1 1v2"/><path d="M3 19 6 11q.3-1 1.5-1H21q1.5 0 1 1.5l-2.5 7Q19 20 18 20H4Z"/></svg>';
function join(dir,name){return (dir?dir+'/':'')+name}
function displayPath(full){
 return full.replace(/^:lib:[^/]+/,function(key){return dirs[key]?dirs[key].title:key.slice(5)});
}
function parentDir(p){return p.slice(0,Math.max(0,p.lastIndexOf('/')))}
function element(tag,cls,into){
 var el=document.createElement(tag);el.className=cls;into.appendChild(el);return el;
}
function columns(){return parseInt(getComputedStyle(videos).getPropertyValue('--columns'),10)||4}
function focusCard(b,vertical){
 if(!b||b.hidden||!b.isConnected||emit('catalogFocus',b))return;
 if(b.parentNode===videos){
  lastCard=b;
  if(!vertical)column=b.indexInGrid%columns();
  selected[path]=b.full;
 }
 b.focus();
}
function drawer(){return !$('shade').hidden}
function mobile(){return !!$('menu').offsetWidth}
function currentDir(){return path===continuing?$('continue'):dirs[path]||$('all')}
function showTree(){
 if(mobile()){
  $('library').classList.add('drawer');$('shade').hidden=false;
  document.querySelector('.content').inert=true;
 }
 focusCard(currentDir());
}
function hideTree(){
 $('library').classList.remove('drawer');$('shade').hidden=true;
 document.querySelector('.content').inert=false;
 focusCard(lastCard||videos.firstChild||$('tiles'));
}
$('menu').onclick=showTree;
$('dismiss').onclick=$('shade').onclick=hideTree;
window.addEventListener('resize',function(){if(drawer()&&!mobile())hideTree()});
function viewMode(rows){
 videos.classList.toggle('list',rows);
 $('tiles').setAttribute('aria-pressed',String(!rows));
 $('rows').setAttribute('aria-pressed',String(rows));
 if(lastCard)column=lastCard.indexInGrid%columns();
}
function setMode(rows){
 viewMode(rows);
 fill();
 try{localStorage.setItem('local-media.layout',rows?'list':'tiles')}catch(e){}
}
$('tiles').onclick=function(){setMode(false)};
$('rows').onclick=function(){setMode(true)};
try{viewMode(localStorage.getItem('local-media.layout')==='list')}catch(e){viewMode(false)}

function highlight(){
 var old=document.querySelector('nav [aria-current]');
 if(old){old.removeAttribute('aria-current');(old.row||old).classList.remove('active')}
 var el=currentDir();el.setAttribute('aria-current','page');(el.row||el).classList.add('active');
}
function unfold(b,open){
 b.group.hidden=!open;
 b.expand.setAttribute('aria-expanded',String(open));
 b.expand.setAttribute('aria-label',(open?'Свернуть ':'Раскрыть ')+b.title);
 b.firstChild.outerHTML=open?openedIcon:folderIcon;
}
function branches(dir,entries){
 var node=dirs[dir], box=dir?node.group:$('folders');
 var names=entries.filter(function(e){return e.size===null}).map(function(e){return e.name});
 var taken=new Set(names.filter(function(name){return name.indexOf(':lib:')!==0}).map(function(name){return name.toLowerCase()}));
 // Reuse the expanded subtrees of unchanged folders on refresh.
 var stale=new Set(box.children);
 names.forEach(function(name){
  var full=join(dir,name),b=dirs[full];
  var label=name;
  if(name.indexOf(':lib:')===0){
   label=name.slice(5);
   var base=label.replace(/ \(\d+\)$/,''),n=2;
   while(taken.has(label.toLowerCase()))label=base+' ('+(n++)+')';
   taken.add(label.toLowerCase());
  }
  if(b&&b.row.parentNode===box){
   b.title=label;b.querySelector('.name').textContent=label;
   stale.delete(b.row);stale.delete(b.group);
   box.appendChild(b.row);box.appendChild(b.group);return;
  }
  var row=element('div','branch',box);
  b=element('button','folder',row);dirs[full]=b;
  b.row=row;b.title=label;b.folderPath=full;
  b.innerHTML=folderIcon+'<span class="name"></span>';b.lastChild.textContent=label;
  b.count=element('small','count',b);
  b.expand=element('button','expand',row);b.expand.owner=b;
  b.expand.innerHTML='<svg viewBox="0 0 24 24"><path d="m9 6 6 6-6 6"/></svg>';
  b.group=element('div','children',box);
  unfold(b,false);
  b.expand.onclick=function(){toggleBranch(b)};
  b.onclick=function(){
   if(full!==path)navigate(full);
   else if(!mobile()&&!b.expand.hidden)toggleBranch(b);
   else hideTree();
  };
 });
 stale.forEach(function(el){
  Array.prototype.forEach.call(el.querySelectorAll('.folder'),function(child){delete dirs[child.folderPath]});
  el.remove();
 });
 if(dir){
  node.loaded=true;node.expand.hidden=!names.length;
  node.count.textContent=names.length?'':entries.length;
  unfold(node,!!names.length&&(!node.group.hidden||path===dir||path.indexOf(dir+'/')===0));
 }
}
async function toggleBranch(b){
 if(!b.group.hidden){
  if(path.indexOf(b.folderPath+'/')===0)navigate(b.folderPath,true);
  unfold(b,false);focusCard(b);return;
 }
 if(b.loaded){unfold(b,true);return}
 if(b.pending)return;
 b.pending=true;b.expand.setAttribute('aria-busy','true');
 try{
  var data=await fetchJson('list',b.folderPath);
  if(dirs[b.folderPath]===b){
   branches(b.folderPath,data.entries);
   if(!b.expand.hidden)unfold(b,true);
   else if(document.activeElement===b.expand||document.activeElement===document.body)focusCard(b);
  }
 }catch(e){$('more').textContent='Не удалось открыть папку «'+b.title+'».'}
 finally{b.pending=false;b.expand.removeAttribute('aria-busy')}
}
$('all').folderPath='';$('continue').folderPath=continuing;
function navigate(p,collapse,enterGrid){
 if(path===p){hideTree();return}
 history.pushState({dir:p},'','#'+encodeURIComponent(p));list(p,true,collapse,enterGrid);
}
function up(){if(path)navigate(parentDir(path))}
$('all').onclick=function(){navigate('')};
$('continue').onclick=function(){navigate(continuing)};
$('refresh').onclick=function(){list(path)};
function subtitle(entry){
 var meta=entry.meta||{};
 return [meta.hdr&&'HDR '+meta.hdr,meta.year,meta.genre].filter(Boolean).join(' · ')||bytes(entry.size);
}
function addVideo(dir,entry,id,shortcut){
 var name=entry.name,full=join(dir,name),b=shortcut?document.createElement('button'):element('button','',videos);
 b.shortcut=shortcut;
 b.full=full;b.title=displayPath(full);b.entry=entry;b.indexInGrid=videos.childElementCount-1;
 b.innerHTML='<div class="art">'+icon('play')+'<b></b></div><div class="info"><span class="name"></span><small></small></div>';
 var art=b.firstChild,tag=art.lastChild,label=b.querySelector('.name');
 tag.textContent=name.slice(name.lastIndexOf('.')+1).toUpperCase();
 label.textContent=name;b.lastChild.lastChild.textContent=subtitle(entry);
 if(ff){
  var img=new Image();img.loading=shortcut?'eager':'lazy';img.alt='';
  img.onload=img.onerror=function(e){
   if(id!==request)return;
   if(e.type==='error')img.remove();
   else{
    img.className='loaded';
    if(img.naturalHeight>img.naturalWidth)art.classList.add('poster');
    if(Math.abs(img.naturalWidth/img.naturalHeight-16/9)>.02){
     var blur=img.cloneNode();blur.className='blur';art.insertBefore(blur,img);
    }
   }
   fetchJson('summary',full).then(function(meta){
    if(id!==request)return;
    entry.meta=meta;entry.title=meta.title;
    label.textContent=entry.title||name;
    if(meta.duration)tag.textContent=clock(Math.ceil(meta.duration));
    if(!b.watchedBefore)b.lastChild.lastChild.textContent=subtitle(entry);
    if(detailCard===b)updateDetails();
   }).catch(function(){});
  };
  art.insertBefore(img,art.firstChild);img.src=api('thumb',full)+'&v='+entry.stamp;
 }
 b.onclick=function(){showDetails(b)};
 return b;
}
// Load one directory at a time, stopping once the screen and a lookahead
// page are full. No recursive filesystem scan on startup.
var batch;
function needMore(){
 return panel.scrollTop+2*panel.clientHeight>=panel.scrollHeight;
}
async function fill(){
 var work=batch;
 if(!work||work.busy||work.next>=work.queue.length||!player.hidden||detailCard)return;
 work.busy=true;
 try{
  while(work.next<work.queue.length&&needMore()){
   var dir=work.queue[work.next++],data;
   try{data=await fetchJson('list',dir)}
   catch(err){
    if(work!==batch)return;
    if(dir===work.root)throw err;
    work.failed++;continue;
   }
   if(work!==batch)return;
   ff=data.ffmpeg;
   emit('catalog',data.modules);
   emit('sort',data.entries);
   if(dir===work.root||dirs[dir]&&!dirs[dir].loaded){
    branches(dir,data.entries);
    if(work.collapse&&dir===work.root)unfold(dirs[dir],false);
    highlight();
   }
   var initial=!videos.childElementCount,restore=null;
   data.entries.forEach(function(entry){
    if(entry.size===null){
     if(!work.saved)work.queue.push(join(dir,entry.name));
     return;
    }
    var full=join(dir,entry.name);
    if(work.saved&&!work.saved[full])return;
    if(work.saved&&!emit('unfinished',{full:full,entry:entry}))return;
    var b=addVideo(dir,entry,work.id);
    if(full===selected[path])restore=b;
   });
   var count=videos.childElementCount;
   $('message').hidden=!!count;
   if(initial&&count&&!detailCard){
    if(work.tree&&!work.enterGrid&&!mobile())focusCard(currentDir());
    else if(!drawer()&&player.hidden)focusCard(restore||videos.firstChild);
   }
   if(work.first||count!==work.count){
    emit('listed',{entries:data.entries,root:dir===work.root,start:work.count,initial:work.first&&!work.tree&&!mobile()&&path!==continuing});
    work.first=false;work.count=count;
   }
   if(!player.hidden||detailCard)break;
  }
  if(work!==batch)return;
  if(work.next===work.queue.length&&!videos.childElementCount){
   $('message').textContent=path===continuing?'Нет незаконченных видео.':'В этой папке пока нет видео.';
   if(!drawer()&&player.hidden)focusCard(mobile()?$('menu'):currentDir());
  }
  $('nv').classList.toggle('loading',work.next<work.queue.length);
  $('more').textContent=work.failed?'Некоторые вложенные папки недоступны.':'';
 }catch(err){
  if(work!==batch)return;
  $('message').hidden=false;$('message').textContent='Папка недоступна. Проверьте сервер и нажмите «Обновить».';
  if(!drawer())focusCard($('refresh'));
 }finally{work.busy=false}
}
panel.addEventListener('scroll',fill);
window.addEventListener('resize',fill);
async function list(p,tree,collapse,enterGrid){
 var id=++request;
 batch=null;path=p;lastCard=null;column=0;
 if(drawer())hideTree();
 emit('directory',p);
 $('heading').title=$('heading').textContent=p===continuing?'Продолжить':p?displayPath(p).split('/').pop():'Все видео';
 $('crumb').textContent=displayPath(parentDir(p)).split('/').join(' / ');
 $('back').hidden=!p;$('apk').hidden=tvApp;
 $('resume').hidden=true;$('nv').textContent='…';$('nv').classList.remove('loading');
 videos.textContent='';panel.scrollTop=0;
 $('message').hidden=false;$('message').textContent='Открываем папку…';$('more').textContent='';
 highlight();
 var root=p===continuing?'':p;
 try{
  // Restore the ancestor chain on browser Back/Forward, including deep folders.
  var parts=root?root.split('/'):[],dir='';
  for(var i=0;i<parts.length;i++){
   var child=join(dir,parts[i]);
   if(!dirs[child]||!tree){
    var data=await fetchJson('list',dir);
    if(id!==request)return;
    branches(dir,data.entries);
   }
   if(!dirs[child])throw Error();
   if(dir)unfold(dirs[dir],true);
   dir=child;
  }
 }catch(e){
  if(id!==request)return;
  $('message').textContent='Папка недоступна. Вернитесь на уровень выше.';focusCard($('back'));return;
 }
 var saved=null,queue=[root];
 if(p===continuing){
  saved=Object.create(null);emit('bookmarks',saved);
  Object.keys(saved).forEach(function(full){
   var dir=parentDir(full);
   if(queue.indexOf(dir)<0)queue.push(dir);
  });
 }
 batch={root:root,tree:tree,id:id,queue:queue,next:0,first:true,count:0,failed:0,saved:saved,collapse:collapse,enterGrid:enterGrid};
 fill();
}

var detailCard=null,currentSetting=null;
function configureSetting(button,title,hint,options,selectedIndex){
 button.hidden=false;
 button.choose=function(index){
  button.changed=true;
  button.choice=(index+options.length)%options.length;
  button.querySelector('strong').textContent=button.title=options[button.choice];
 };
 button.choose(selectedIndex||0);
 button.changed=false;
 button.onclick=function(){
  currentSetting=button;
  button.setAttribute('aria-expanded','true');
  $('settingsTitle').textContent=title;$('settingsHint').textContent=hint;
  var list=$('presets');list.textContent='';
  options.forEach(function(name,i){
   var item=element('button','',list);
   item.textContent=name;
   item.setAttribute('aria-pressed',String(i===button.choice));
   item.onclick=function(){button.choose(i);hideSettings();focusCard($('watch'))};
  });
  button.parentNode.hidden=true;$('settingsMenu').hidden=false;
  focusCard(list.children[button.choice]);
 };
}
function hideSettings(){
 if(!currentSetting)return;
 $('settingsMenu').hidden=true;currentSetting.parentNode.hidden=false;
 currentSetting.setAttribute('aria-expanded','false');currentSetting=null;
}
function updateDetails(){
 var b=detailCard,entry=b.entry,meta=entry.meta||{},mark=b.mark;
 $('movieName').textContent=entry.title||entry.name;
 $('movieMeta').textContent=[meta.hdr&&'HDR '+meta.hdr,meta.year,meta.genre,meta.duration&&clock(meta.duration),bytes(entry.size)].filter(Boolean).join(' · ');
 $('moviePath').textContent=b.full===entry.name&&!entry.title?'':displayPath(b.full);
 $('movieProgress').textContent=mark&&mark.done?'Просмотрено':mark&&mark.time?'Остановились на '+clock(mark.time):'';
 $('watch').textContent=mark&&mark.time?'▶ Продолжить':'▶ Смотреть';
 $('restart').hidden=!(mark&&mark.time);
 $('mark').textContent=mark&&mark.done?'Снять отметку':'Отметить просмотренным';
 $('movieArt').textContent='';$('movieArt').appendChild(b.firstChild.cloneNode(true));
}
function showDetails(b,restore){
 if(!restore)history.pushState({detail:b.full,dir:path},'','#details');
 detailCard=b;selected[path]=b.full;
 if(!b.shortcut)lastCard=b;
 b.infoRequest=ff?fetchJson('info',b.full):null;
 emit('details',b);
 updateDetails();$('details').hidden=false;
 $('sidebar').inert=document.querySelector('.content').inert=true;
 $('watch').focus();
}
function dismissDetails(){
 hideSettings();
 $('details').hidden=true;$('movieArt').textContent='';
 $('sidebar').inert=document.querySelector('.content').inert=false;
 focusCard(detailCard.shortcut||detailCard);detailCard=null;
 fill();
}
async function watchMovie(restart){
 var b=detailCard;
 if(window.mediaActivity&&!await mediaActivity.ensure(true))return;
 if(!b||b!==detailCard)return;
 emit('startOptions');
 dismissDetails();
 history.replaceState({movie:b.full,dir:path},'','#play');
 openMovie(b.full,b.entry.name,b.shortcut||b,restart?0:b.mark&&b.mark.time,b.entry,b.infoRequest);
}
$('cancelDetails').onclick=function(){history.back()};
$('details').onclick=function(e){if(e.target===$('details'))history.back()};
$('watch').onclick=function(){watchMovie(false)};
$('restart').onclick=function(){watchMovie(true)};
$('mark').onclick=function(){
 emit('mark',detailCard);
 if(path===continuing)history.back();
 else updateDetails();
};
function detailsKey(key){
 var el=document.activeElement;
 if(currentSetting&&key==='Back'){
  var from=currentSetting;hideSettings();focusCard(from);return true;
 }
 if(el.choose&&!el.disabled&&(key==='ArrowLeft'||key==='ArrowRight')){
  el.choose(el.choice+(key==='ArrowLeft'?-1:1));return true;
 }
 var buttons=Array.prototype.filter.call($('details').querySelectorAll('button'),function(b){return !b.disabled&&!!b.offsetWidth});
 var i=buttons.indexOf(document.activeElement);
 if(key==='Back')history.back();
 else if(key==='Enter'&&i>=0)buttons[i].click();
 else if(/^Arrow/.test(key)){
  var delta=key==='ArrowUp'||key==='ArrowLeft'?-1:1;
  focusCard(buttons[(i+delta+buttons.length)%buttons.length]);
 }else return false;
 return true;
}
window.onpopstate=function(e){
 var state=e.state||{};
 if(detailCard){
  var refresh=path===continuing&&detailCard.mark&&detailCard.mark.done;
  dismissDetails();
  if(state.dir===path&&!refresh)return;
 }
 if(state.detail&&state.dir===path&&lastCard&&lastCard.full===state.detail){
  showDetails(lastCard,true);return;
 }
 if(!player.hidden){closeMovie();if(state.dir===path)return}
 if(state.movie&&path===state.dir&&lastButton&&lastButton.isConnected){
  openMovie(state.movie,state.movie.split('/').pop(),lastButton);return;
 }
 list(state.dir||'');
};
function move(key){
 var from=document.activeElement,left=key==='ArrowLeft',right=key==='ArrowRight',upward=key==='ArrowUp';
 var main=lastCard||videos.firstChild||$('tiles');
 if($('sidebar').contains(from)){
  from=from.owner||from;
  var rows=Array.prototype.filter.call($('sidebar').querySelectorAll('button:not(.expand)'),function(b){return !!b.offsetWidth});
  var at=rows.indexOf(from);
  if(left){
   if(from.group&&!from.group.hidden)toggleBranch(from);
   else if(from.folderPath&&parentDir(from.folderPath))focusCard(dirs[parentDir(from.folderPath)]);
   else if(drawer())hideTree();
  }else if(right){
   if(from.folderPath!==undefined&&from.folderPath!==path)navigate(from.folderPath,false,true);
   else hideTree();
  }else focusCard(rows[at+(upward?-1:1)]);
  return;
 }
 if(from.parentNode!==videos){
  var bar=Array.prototype.filter.call(document.querySelectorAll('header button,header a'),function(b){return !!b.offsetWidth});
  var pos=bar.indexOf(from);
  if(left&&pos<=0)showTree();
  else if(left||right)focusCard(bar[pos+(left?-1:1)]);
  else if(!upward)focusCard(main);
  return;
 }
 var n=columns(),items=videos.children,i=from.indexInGrid,col=i%n,row=i-col;
 if(left&&!col)showTree();
 else if(left)focusCard(items[i-1]);
 else if(right&&col<n-1)focusCard(items[i+1]);
 else if(upward&&!row)focusCard($('tiles'));
 else if(upward||(!right&&row+n<items.length)){
  focusCard(items[Math.min(row+(upward?-n:n)+column,items.length-1)],true);
 }
}
