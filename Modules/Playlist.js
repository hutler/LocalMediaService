(function(){
 var Q=PlaylistQueue,ns='local-media.playlists.',cache=Object.create(null),volatile=false;
 var orders={normal:'По порядку',reverse:'В обратном порядке',shuffle:'Перемешать',random:'Случайный',new:'Сначала новые',old:'Сначала старые',custom:'Свой порядок'};
 var fades={'0':'Выключен','1':'1 секунда','2':'2 секунды','3':'3 секунды','5':'5 секунд'};
 var repeats={off:'Выключен',all:'Весь список',one:'Один ролик'};
 var logo='<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 5h17M3 11h10M3 17h7"/><path d="M16 12v9l6-4.5Z" fill="currentColor"/></svg>';
 var create=element('button','pill',document.querySelector('header'));
 create.id='createPlaylist';create.title='Плейлист из папки';create.setAttribute('aria-label',create.title);
 create.innerHTML=logo+'<span>Плейлист</span>';
 $('refresh').before(create);
 var saved=element('button','location',$('continue').parentNode);
 saved.id='savedPlaylists';saved.innerHTML=logo+'Плейлисты';$('continue').after(saved);
 var modal=element('div','plOverlay',document.body),box=element('section','plBox',modal);
 modal.hidden=true;box.setAttribute('role','dialog');box.setAttribute('aria-modal','true');
 box.setAttribute('aria-labelledby','plTitle');
 var previous=control('Предыдущий ролик','M5 5v14M19 5 8 12l11 7Z',function(){change(-1)});
 var next=control('Следующий ролик','M19 5v14M5 5l11 7-11 7Z',function(){change(1)});
 var queue=control('Очередь','',function(){edit(session,true)});
 var session=null,cursor=null,op=0,source=null,back=null,generation=0,lastWrite=0;
 var failed=new Set(),pendingEnd=false,switching=false;
 function control(title,d,click){
  var b=element('button','pill plControl',document.querySelector('.title'));
  b.hidden=true;b.title=title;b.setAttribute('aria-label',title);
  b.innerHTML=d?'<svg viewBox="0 0 24 24"><path d="'+d+'"/></svg>':logo;
  b.onclick=click;return b;
 }
 function read(key,fallback){
  try{return JSON.parse(cache[key]||localStorage.getItem(ns+key))||fallback}catch(e){return fallback}
 }
 function write(key,value){
  var json=JSON.stringify(value);
  try{
   if(value===null)localStorage.removeItem(ns+key);
   else localStorage.setItem(ns+key,json);
   delete cache[key];
  }catch(e){cache[key]=json;volatile=true}
 }
 function folder(dir){return displayPath(dir)||'Все видео'}
 function label(q){return q.name||folder(q.dir)}
 function count(q){return q.items.length+' видео'}
 function listIds(){return read('names',[])}
 function remember(q){
  if(q.sharedName)return;
  var prefs={order:q.order,repeat:q.repeat,fade:q.fade,watched:q.watched,recursive:q.recursive};
  if(q.order==='custom')prefs.items=q.items;
  write('folder/'+q.dir,prefs);
 }
 function saveNamed(q){
  if(!q.id)return;
  write('list/'+q.id,q);
  var ids=listIds();
  if(ids.indexOf(q.id)<0)write('names',[q.id].concat(ids));
 }
 function stored(){
  var q=read('queue'),c=read('cursor');
  if(q&&!q.fade)q.fade='2';
  return q&&c&&q.items[c.index]&&q.token===c.token?{q:q,c:c}:null;
 }
 function row(into,title,value,click){
  var b=element('button','plRow',into);b.type='button';
  var name=element('span','name',b);name.textContent=title;b.title=title;
  if(value)element('strong','',b).textContent=value;
  b.onclick=click;return b;
 }
 function focus(b){if(b&&b.isConnected){b.focus();b.scrollIntoView({block:'nearest'})}}
 function page(title,sub,onBack,side){
  ++generation;
  if(modal.hidden){
   source=document.activeElement;
   (player.hidden?document.body:player).appendChild(modal);
   modal.hidden=false;
   if(player.hidden)$('library').inert=true;else show();
  }
  modal.classList.toggle('plSide',!!side);
  box.textContent='';back=onBack||close;
  var head=element('div','plTop',box);
  var text=element('div','',head);
  var h=element('h2','name',text);h.id='plTitle';h.textContent=title;
  element('div','plSub',text).textContent=sub;
  var x=element('button','plX',head);x.textContent='×';x.setAttribute('aria-label','Назад');x.onclick=back;
  if(volatile)element('div','plAlert',box).textContent='Память заполнена. Изменения сохранены только до перезагрузки.';
  var body=element('div','plBody',box);
  x.focus();return body;
 }
 function close(){
  ++generation;
  if(modal.hidden)return;
  modal.hidden=true;box.textContent='';$('library').inert=false;back=null;
  var target=source;source=null;
  if(player.hidden){
   var shelf=$('bladePlaylists');
   if(shelf&&!shelf.hidden){
    var index=Array.prototype.indexOf.call(shelf.querySelectorAll('button'),target);
    renderShelf(shelf);target=shelf.querySelectorAll('button')[index]||shelf.querySelector('button');
   }
   focus(target&&target.offsetWidth?target:create);
  }else{
   $('play').focus();show();
   if(pendingEnd&&!switching){pendingEnd=false;change(1,true)}
  }
 }
 modal.onclick=function(e){if(e.target===modal)back()};
 function navigatePanel(key){
  var el=document.activeElement;
  if(key==='Back'){back();return}
  if(key==='Enter'){if(box.contains(el))el.click();return}
  if(key==='MediaPlayPause'||key==='MediaPlay'||key==='MediaPause'){
   if(!player.hidden)playerKey(key);
   return;
  }
  if(!/^Arrow/.test(key)&&key!=='Tab')return;
  var delta=key==='ArrowLeft'||key==='ArrowUp'?-1:1;
  if(el.adjust&&/Left|Right/.test(key)){el.adjust(delta);return}
  if(el.move&&/Up|Down/.test(key)){el.move(delta);return}
  var buttons=Array.prototype.slice.call(box.querySelectorAll('button:not(:disabled)'));
  var pos=buttons.indexOf(el);
  focus(buttons[(pos+delta+buttons.length)%buttons.length]);
 }
 function choice(body,title,q,key,values,change){
  var codes=Object.keys(values),b=row(body,title,'‹ '+values[q[key]]+' ›',function(){b.adjust(1)});
  b.adjust=function(d){
   var i=codes.indexOf(String(q[key])),value=codes[(i+d+codes.length)%codes.length];
   q[key]=typeof q[key]==='boolean'?value==='true':value;
   b.lastChild.textContent='‹ '+values[value]+' ›';change(b);
  };
  return b;
 }
 var shared=[],reading=false;
 function drawShared(block){
  var focused=document.activeElement,wasHere=block.contains(focused);
  var into=block.parentNode;
  block.textContent='';
  if(shared.length)element('h3','plCaption',block).textContent='С сервера';
  var replacement;
  shared.forEach(function(r){
   var b=row(block,r.name,'›',function(){
    var q=Object.assign(Q.defaults(r.dir),r,{sharedName:r.name});
    configure(q,false);
   });
   b.dataset.shared=r.name;
   element('small','name',b).textContent=orders[r.order]+' · '+(r.recursive?'С подпапками':'Только эта папка')+' · '+repeats[r.repeat];
   if(wasHere&&focused.dataset.shared===r.name)replacement=b;
  });
  if(wasHere)focus(replacement||into.querySelector('button'));
 }
 // Poll only while a shelf is visible. This request never renews the sleep lease.
 async function syncShared(){
  if(reading||document.hidden||!player.hidden)return;
  var host=document.querySelector('.plBody .plShared')||document.querySelector('#bladePlaylists:not([hidden]) .plShared');
  if(!host||!host.isConnected||!host.offsetWidth||(!modal.hidden&&!box.contains(host)))return;
  reading=true;
  try{
   var r=await fetch('/playlists');
   if(!r.ok)throw Error();
   var data=await r.json();
   if(!Array.isArray(data))throw Error();
   if(host.isConnected&&JSON.stringify(data)!==JSON.stringify(shared)){
    shared=data;drawShared(host);
   }
   host.removeAttribute('data-error');
  }catch(e){host.setAttribute('data-error','Нет связи с сервером. Повторяем подключение…')}
  finally{reading=false}
 }
 setInterval(syncShared,5000);
 document.addEventListener('visibilitychange',syncShared);
 function shelfRows(into){
  var last=stored();
  if(last){
   var b=row(into,'Продолжить · '+label(last.q),(last.c.index+1)+' / '+last.q.items.length,function(){launch(last.q,last.c)});
   b.classList.add('plMain');
   element('small','name',b).textContent=last.q.items[last.c.index].split('/').pop()+' · '+clock(last.c.time);
  }
  drawShared(element('div','plShared',into));
  requestAnimationFrame(syncShared);
  row(into,'＋ Создать из папки','›',function(){browse(path===continuing?'':path)});
  var ids=listIds();
  element('h3','plCaption',into).textContent=ids.length?'На этом устройстве':'Личных плейлистов пока нет';
  ids.forEach(function(id){
   var q=read('list/'+id);
   if(!q)return;
   var b=row(into,q.name,count(q),function(){configure(q,true)});
   element('small','name',b).textContent=folder(q.dir)+' · '+orders[q.order];
  });
 }
 function renderShelf(into){
  into.textContent='';
  element('h2','',into).textContent='Плейлисты';
  element('div','plSub',into).textContent='Общие и личные подборки';
  shelfRows(into);
 }
 function library(){
  var body=page('Плейлисты','Общие и личные подборки',close);
  shelfRows(body);focus(body.querySelector('button'));
 }
 function home(){
  if($('bladePlaylists')&&!$('bladePlaylists').hidden)close();else library();
 }
 function fresh(dir){
  var q=Object.assign(Q.defaults(dir),read('folder/'+dir,{}));
  configure(q,false);
 }
 async function browse(dir){
  var body=page('Выберите папку',folder(dir),home);
  var token=generation;
  var use=row(body,'Использовать эту папку','›',function(){fresh(dir)});
  focus(use);
  if(dir)row(body,'↑ На уровень выше','',function(){browse(parentDir(dir))});
  try{
   var data=await fetchJson('list',dir);
   if(token!==generation)return;
   data.entries.forEach(function(e){
    if(e.size===null)row(body,displayPath(e.name),'›',function(){browse(join(dir,e.name))});
   });
  }catch(e){element('p','',body).textContent='Не удалось открыть папку'}
 }
 saved.onclick=function(){if(drawer())hideTree();library()};
 create.onclick=function(){if(path===continuing)library();else fresh(path)};
 var scans=new WeakMap();
 function arrange(q,data,preserve){
  if(q.sharedName&&q.order==='custom'&&!q.items.length)q.items=data.preferred||[];
  q.items=Q.build(q,data.folders,function(entries){emit('sort',entries)},function(item){return emit('watched',item)},preserve);
 }
 async function scan(q){
  var url=api('playlist',q.dir)+'&recursive='+q.recursive;
  if(q.sharedName)url+='&shared='+encodeURIComponent(q.sharedName);
  var r=await fetch(url);
  if(r.status===413)throw Error('Слишком много файлов. Выберите папку поменьше.');
  if(r.status===429)throw Error('Сервер уже собирает списки. Повторите чуть позже.');
  if(!r.ok)throw Error('Папка недоступна. Проверьте подключение к серверу.');
  return r.json();
 }
 function named(q,copy,done){
  var text=window.prompt('Название плейлиста',label(q).slice(0,80));
  if(!text||!text.trim())return;
  if(copy||!q.id)q.id=Date.now().toString(36)+Math.random().toString(36).slice(2);
  delete q.sharedName;
  q.name=text.trim().slice(0,80);
  saveNamed(q);remember(q);done();
 }
 function removeList(q){
  var body=page('Удалить «'+q.name+'»?','Файлы останутся в папке.',function(){configure(q,true)});
  focus(row(body,'Отмена','',back));
  row(body,'Удалить плейлист','',function(){
   write('names',listIds().filter(function(id){return id!==q.id}));write('list/'+q.id,null);home();
  });
 }
 function configure(q,existing){
  if(!q.fade)q.fade='2';
  var body=page(label(q),folder(q.dir),q.id||q.sharedName?home:close);
  var status=box.querySelector('.plSub'),seq=0;
  var play=row(body,'▶  Воспроизвести','',function(){remember(q);saveNamed(q);launch(q,Q.begin(q))});
  play.classList.add('plMain');
  var preview=row(body,'Посмотреть и изменить','›',function(){edit(q,false)});
  function countItems(data){
   status.textContent=(q.sharedName?'С сервера · ':'')+count(q)+(data&&data.skipped?' · Недоступных папок: '+data.skipped:'')+(q.id?' · '+folder(q.dir):'');
   play.disabled=preview.disabled=!q.items.length;
  }
  async function rebuild(force,preserve){
   var token=generation,current=++seq;
   status.textContent='Собираем список…';
   play.disabled=preview.disabled=storeList.disabled=true;
   try{
    var cached=scans.get(q);
    var recursive=q.recursive;
    var data=(!force&&cached&&cached.recursive===recursive&&cached.data)||await scan(q);
    if(token!==generation||current!==seq)return;
    scans.set(q,{recursive:recursive,data:data});arrange(q,data,preserve);countItems(data);
    storeList.disabled=!q.items.length;
    if(document.activeElement===box.querySelector('.plX')||document.activeElement===document.body)focus(play.disabled?order:play);
   }catch(e){
    if(token!==generation||current!==seq)return;
    status.textContent=e.message;focus(refresh);
   }
  }
  var order=choice(body,'Порядок',q,'order',orders,function(){rebuild(false,false)});
  choice(body,'Повтор',q,'repeat',repeats,function(){});
  choice(body,'Кроссфейд',q,'fade',fades,function(){});
  choice(body,'Подпапки',q,'recursive',{true:'Включены',false:'Выключены'},function(){rebuild(true,true)});
  choice(body,'Просмотренные',q,'watched',{true:'Включать',false:'Пропускать'},function(){rebuild(false,true)});
  var storeList=row(body,q.id?'Сохранить изменения':q.sharedName?'Сохранить личную копию…':'Сохранить как…','',function(){
   if(!q.id){named(q,false,function(){configure(q,true)});return}
   remember(q);saveNamed(q);home();
  });
  var refresh=row(body,'Обновить из папки','↻',function(){if(q.sharedName)q.items=[];rebuild(true,true)});
  if(q.excluded.length)row(body,'Вернуть исключённые',String(q.excluded.length),function(){
   q.excluded=[];this.hidden=true;focus(refresh);rebuild(true,true);
  });
  if(q.id){
   row(body,'Переименовать','',function(){named(q,false,function(){configure(q,true)})});
   row(body,'Удалить плейлист','',function(){removeList(q)});
  }
  row(body,'Все плейлисты','›',library);
  row(body,'Отмена','',close);
  if(existing){
   countItems();storeList.disabled=!q.items.length;focus(play.disabled?order:play);
  }
  else rebuild(true,false);
 }
 function edit(q,live,selected,moving){
  var index=selected===undefined?(live?cursor.index:0):selected;
  var current=live?file:'';
  var body=page(moving?'Перемещение · ↑ ↓':label(q),count(q)+' · '+orders[q.order],
   function(){
    if(moving){edit(q,live,index);return}
    if(live)close();else configure(q,true);
   },live);
  function changed(){
   if(live){
    cursor.index=q.items.indexOf(current);cursor.past=[];
    remember(q);saveSession();
   }
  }
  function move(delta){
   var to=index+delta;
   if(to<0||to>=q.items.length)return;
   Q.move(q,index,to);changed();edit(q,live,to,true);
  }
  function actions(i){
   var full=q.items[i];
   var body=page(full.split('/').pop(),displayPath(parentDir(full)),function(){edit(q,live,i)},live);
   focus(row(body,live&&full===current?'Вернуться к видео':'▶  Воспроизвести отсюда','',function(){
    if(live&&full===current){close();return}
    if(!live){remember(q);saveNamed(q)}
    launch(q,Q.begin(q,i));
   }));
   row(body,'Переместить','↑ ↓',function(){edit(q,live,i,true)});
   if(q.items.length>1&&current!==full)row(body,'Исключить из очереди','',function(){
    q.excluded.push(full);q.items.splice(i,1);changed();edit(q,live,Math.min(q.items.length-1,i));
   });
   row(body,'Назад','',back);
  }
  if(moving){
   row(body,'Переместить выше','↑',function(){move(-1)});
   row(body,'Переместить ниже','↓',function(){move(1)});
   row(body,'Готово','OK',back);
  }else if(live){
   choice(body,'Повтор',q,'repeat',repeats,function(){saveSession();remember(q)});
   choice(body,'Кроссфейд',q,'fade',fades,function(){saveSession();remember(q)});
   row(body,'Перемешать оставшиеся','↝',function(){
    var rest=q.items.slice(cursor.index+1);
    q.items=q.items.slice(0,cursor.index+1).concat(Q.shuffle(rest));
    q.order='custom';changed();edit(q,true);
   });
   row(body,'Сохранить как…','',function(){named(q,true,function(){saveSession();edit(q,true)})});
  }else row(body,'Готово','',back);
  var pageSize=40,start=Math.floor(index/pageSize)*pageSize,selectedRow;
  if(start>0)row(body,'↑ Предыдущие','',function(){edit(q,live,start-1)});
  q.items.slice(start,start+pageSize).forEach(function(full,n){
   var i=start+n;
   var b=row(body,(full===current?'▶  ':emit('queueWatched',full)?'✓  ':'')+full.split('/').pop(),String(i+1),function(){
    if(!moving)actions(i);
    else if(i===index)back();
    else move(i-index);
   });
   var dir=parentDir(full);
   if(dir!==q.dir)element('small','name',b).textContent=displayPath(dir);
   if(full===current)b.classList.add('plCurrent');
   if(i===index){
    selectedRow=b;
    if(moving){b.move=move;b.classList.add('plMain')}
   }
  });
  if(start+pageSize<q.items.length)row(body,'↓ Следующие','',function(){edit(q,live,start+pageSize)});
  focus(selectedRow);
 }
 function controls(){
  queue.hidden=previous.hidden=next.hidden=!session;
  if(!session)return;
  queue.innerHTML=logo+'<span>'+(cursor.index+1)+' / '+session.items.length+'</span>';
  previous.disabled=session.order==='random'?!cursor.past.length:cursor.index===0&&session.repeat!=='all';
  next.disabled=session.repeat!=='all'&&(session.order==='random'?cursor.past.length:cursor.index)===session.items.length-1;
 }
 function saveSession(){
  controls();write('queue',session);write('cursor',cursor);
 }
 function position(){
  if(!session||switching||v.error||v.ended||v.seeking||loadingAt!==null||file!==session.items[cursor.index])return;
  var at=now();
  if(!isFinite(at)||at<0)return;
  cursor.time=at;lastWrite=Date.now();write('cursor',cursor);
 }
 function message(text){
  if(!modal.hidden)box.querySelector('.plSub').textContent=text;
  else if(!player.hidden){$('notice').textContent=text;show()}
  else{var body=page('Плейлист',text,close);focus(row(body,'Назад','',close))}
 }
 function change(delta,automatic){
  if(!session||switching)return;
  var c=Q.step(session,cursor,delta,automatic);
  if(!c){
   if(automatic){
    write('cursor',null);write('queue',null);
    message('Плейлист завершён');
   }
   return;
  }
  launch(session,c,delta);
 }
 function unavailable(){
  if(!session)return;
  failed.add(file);
  if(failed.size>=session.items.length){message('Нет доступных роликов');return}
  var candidate=Q.step(session,cursor,1,false);
  if(!candidate){message('Не удалось открыть последний ролик');return}
  launch(session,candidate,1);
 }
 var early=false,hdr=false;
 function remaining(){
  var total=duration||(!pc&&isFinite(v.duration)?v.duration:0);
  return total-now();
 }
 function overlap(){
  if(!session||!Number(session.fade)||switching||early||!modal.hidden||emit('busy')||
    v.paused||v.ended||v.error||v.seeking||loadingAt!==null||dragging||pending!==null||
    (v.native&&!v.handoff)||document.hidden)return;
  var left=remaining();
  if(left<.25||left>Math.min(Number(session.fade), (now()+left)/3))return;
  var c=Q.step(session,cursor,1,true);
  if(!c)return;
  early=true;
  launch(session,c,1,true);
 }
 async function launch(q,c,delta,blend){
  if(switching||!q.items.length)return;
  var token=++op,first=player.hidden,initial=generation;
  switching=true;
  if(!delta)failed.clear();
  pendingEnd=false;
  try{
   if(window.mediaActivity&&!await mediaActivity.ensure(true))return;
   var entry,full;
   // Validate only the next item. Never loop indefinitely on an offline folder.
   for(var i=0;i<q.items.length&&c;i++){
    if(op!==token||generation!==initial)return;
    full=q.items[c.index];
    if(q.order==='random'&&failed.has(full)){
     c.index=q.items.findIndex(function(p){return !failed.has(p)});
     if(c.index<0)break;
     full=q.items[c.index];
    }
    if(!failed.has(full)){
     var r=await fetch(api('entry',full));
     if(r.ok){
      var item=await r.json();
      // Watched filtering belongs to generation. Marking a clip finished
      // during this session must not disable repeat-one or repeat-all.
      entry=item;break;
     }else if(r.status!==404)throw Error();
     failed.add(full);
    }
    c=Q.step(q,c,delta||1,false);
   }
   if(token!==op||generation!==initial)return;
   if(!entry){message('Нет доступных роликов в выбранном направлении');return}
   var info=null,mix=null;
   if(blend){
    if(ff)info=await fetchJson('info',full).catch(function(){return null});
    if(token!==op||generation!==initial||!modal.hidden)return;
    if(!v.ended){
     if(v.paused||v.seeking||v.error||loadingAt!==null||document.hidden||dragging||pending!==null||
       remaining()>Number(session.fade)+.2||remaining()<0)return;
     var size=String(info&&info.size||'').split('x');
     mix={left:Math.max(.1,remaining()),single:hdr||!!(info&&info.hdr)||v.videoWidth>1920||
          v.videoHeight>1080||Number(size[0])>1920||Number(size[1])>1080};
     emit('finished',null);
    }
   }
   if(c.stamp!==entry.stamp)c.time=0;
   c.stamp=entry.stamp;
   var button=source||(first?document.activeElement:lastButton)||create;
   close();
   if(!first)stopMovie(mix);
   if(!q.token)q.token=Date.now().toString(36);
   c.token=q.token;
   var changed=q!==session;
   session=q;cursor=c;
   if(changed)saveSession();else{controls();write('cursor',c)}
   history[first?'pushState':'replaceState']({movie:full,dir:path},'','#play');
   openMovie(full,entry.name,button,c.time,entry,info?Promise.resolve(info):null);
  }catch(e){if(token===op&&generation===initial)message('Нет связи с сервером. Повторите попытку.')}
  finally{if(token===op){switching=false;if(blend)early=false}}
 }
 onMedia('timeupdate',function(){if(Date.now()-lastWrite>=3000)position();overlap()});
 onMedia('pause',position);
 onMedia('seeked',position);
 onMedia('playing',function(){failed.clear();pendingEnd=false;position()});
 window.addEventListener('pagehide',position);
 window.addEventListener('popstate',function(){if(!modal.hidden){pendingEnd=false;close()}});
 modules.push({
  playlistShelf:renderShelf,
  open:function(){hdr=false;early=false},
  metadata:function(info){hdr=!!info.hdr},
  playlistKey:function(key){
   if(!modal.hidden){navigatePanel(key);return true}
   if(!session)return false;
   if(key==='MediaTrackNext'||key==='MediaTrackPrevious'){
    change(key==='MediaTrackNext'?1:-1);return true;
   }
  },
  queueActive:function(){return !!session},
  queueEnded:function(){
   if(!session)return false;
   emit('finished',null);
   if(!modal.hidden)pendingEnd=true;
   else if(!early)change(1,true);
   return true;
  },
  queueError:function(){if(session){unavailable();return true}},
  busy:function(){return !modal.hidden&&!player.hidden},
  returned:function(){
   var shelf=$('bladePlaylists');
   if(shelf&&!shelf.hidden){
    renderShelf(shelf);lastButton=shelf.querySelector('button');focus(lastButton);
   }
  },
  catalogFocus:function(){return !modal.hidden},
  close:position,
  endSession:function(){
   ++op;pendingEnd=switching=false;
   session=cursor=null;failed.clear();controls();
  }
 });
})();
