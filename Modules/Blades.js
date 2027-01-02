(function(){
 var key='local-media.blades',library=$('library'),enabled=false,active=0,tabs=[],toggle;
 var content=library.querySelector('.content'),playlistIndex=3,settingsIndex=4,returnTo=0;
 var shelf=element('section','',content);
 shelf.id='bladePlaylists';shelf.hidden=true;
 var guide=element('div','bladeGuide',content);
 guide.innerHTML='<span><kbd>← →</kbd> Разделы</span><span><kbd>OK</kbd> Открыть</span><span><kbd>↑</kbd> Настройки</span>';
 var settings=element('section','',content);
 settings.id='bladeSettings';settings.hidden=true;
 settings.setAttribute('aria-labelledby','bladeTitle');
 settings.innerHTML='<h2 id="bladeTitle"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 6h5m4 0h9M3 12h10m4 0h4M3 18h3m4 0h11"/><circle cx="10" cy="6" r="2"/><circle cx="15" cy="12" r="2"/><circle cx="8" cy="18" r="2"/></svg>Настройки</h2>';
 var body=element('div','bladeOptions',settings);
 var qualityKey=key+'.quality',height=null;
 var quality=element('div','bladeQuality',body);quality.hidden=true;
 var qualityTitle=element('h3','',quality);
 qualityTitle.id='bladeQualityTitle';qualityTitle.textContent='Качество видео по умолчанию';
 var presets=element('div','',quality);
 presets.setAttribute('role','group');presets.setAttribute('aria-labelledby',qualityTitle.id);
 function qualityOptions(options){
  var saved;
  try{saved=localStorage.getItem(qualityKey)}catch(e){}
  function select(h){
   height=h;
   options.heights.forEach(function(value,i){
    presets.children[i].setAttribute('aria-pressed',String(value===h));
   });
  }
  options.heights.forEach(function(h,i){
   if(saved===String(h))height=h;
   var b=element('button','',presets);b.textContent=options.labels[i];
   b.onclick=function(){
    select(h);
    try{
     if(h===null)localStorage.removeItem(qualityKey);
     else localStorage.setItem(qualityKey,String(h));
    }catch(e){}
   };
  });
  select(height);
 }
 function selectedQuality(){return !quality.hidden&&presets.querySelector('[aria-pressed=true]')}
 var controls=element('div','bladeControls',body);
 var picker=element('div','bladeOptions bladePicker',settings);picker.hidden=true;
 var cancel=element('button','bladeCancel',picker);
 cancel.innerHTML=icon('back')+'Назад';
 var caption=element('h3','',picker),choices=element('div','',picker);
 var hint=element('p','',picker),source=null;
 function closePicker(){
  if(!source)return;
  var focus=source;source=null;picker.hidden=true;body.hidden=false;
  backHint.textContent='К вкладкам';
  focus.setAttribute('aria-expanded','false');
  if(!settings.hidden)focus.focus();
 }
 cancel.onclick=closePicker;
 function option(name,title,values,description,change){
  var b=element('button','',controls),storage=key+'.'+name;
  b.dataset.option=name;b.setAttribute('aria-expanded','false');
  element('span','',b).textContent=title;
  var value=element('strong','',b);
  var codes=Object.keys(values);
  function showValue(code){
   b.value=codes.indexOf(code)>=0?code:codes[0];
   value.textContent=values[b.value];
  }
  var saved;
  try{saved=localStorage.getItem(storage)}catch(e){}
  showValue(saved);
  b.onclick=function(){
   source=b;b.setAttribute('aria-expanded','true');
   caption.textContent=title;hint.textContent=description;choices.textContent='';
   codes.forEach(function(code){
    var item=element('button','',choices);
    item.textContent=values[code];item.setAttribute('aria-pressed',String(code===b.value));
    item.onclick=function(){
     showValue(code);
     if(change)change(code);
     else try{localStorage.setItem(storage,code)}catch(e){}
     closePicker();
    };
   });
   body.hidden=true;picker.hidden=false;backHint.textContent='Отменить';
   choices.querySelector('[aria-pressed=true]').focus();
  };
  b.setValue=showValue;
  return b;
 }
 var audio,subtitles;
 function trackLanguages(languages){
  audio=option('audio','Язык озвучки',Object.assign({auto:'Авто'},languages),
   'Сначала используется выбор для сериала. Если нужного языка нет, звучит первая дорожка.');
  subtitles=option('subs','Субтитры',Object.assign({off:'Выключены'},languages),
   'Для новых фильмов и сериалов. Выбор в карточке видео имеет приоритет.');
  controls.insertBefore(audio,advance);controls.insertBefore(subtitles,advance);
 }
 var advance=option('advance','Следующая серия',{auto:'Автоматически',ask:'По кнопке OK'},
  'Автоматический переход запускает следующую серию через 5 секунд. Его можно отменить.');
 var layout=option('layout','Вид каталога',{tiles:'Плитки',list:'Список'},
  'Вид каталога меняется и в обычном режиме.',function(code){setMode(code==='list')});
 var buffer=option('buffer','Буфер через ПК',
  {server:'Как на сервере',auto:'Авто',s5:'5 с',s15:'15 с',s30:'30 с',s60:'60 с'},
  'Запас видео на этом устройстве при просмотре через ПК. В режиме «Авто» после остановок на подкачку запас растёт с 15 до 30 и затем до 60 секунд. Прямым потоком управляет телевизор.');
 var hdr=option('hdr','Режим HDR',{auto:'Авто',original:'Оригинал HDR',sdr:'HDR → SDR'},
  'Авто учитывает поддержку HDR и выбранное качество. Оригинал передаёт видео без уменьшения разрешения. Если плеер не откроет HDR, сервер попробует SDR. Для блеклой картинки выберите HDR → SDR.');
 hdr.hidden=buffer.hidden=true;
 element('h3','',body).textContent='Цветовая тема';
 var themes=element('div','',body);
 var exit=element('button','bladeExit',body);
 exit.innerHTML=icon('back')+'Вернуть обычный каталог';
 exit.onclick=function(){setEnabled(false)};
 var help=element('div','bladeHelp',settings);
 help.innerHTML='<span><kbd>OK</kbd> Выбрать</span><span><kbd>Назад</kbd> <span>К вкладкам</span></span>';
 var backHint=help.querySelector('span span');
 try{enabled=localStorage.getItem(key)==='on'}catch(e){}
 var profile={key:key+'.theme',theme:'lime',container:themes};
 if(enabled)emit('themeProfile',profile);
 function paint(i){
  var previous=active;active=i;
  if(i===settingsIndex&&previous!==i)returnTo=previous;
  settings.hidden=!enabled||active!==settingsIndex;
  shelf.hidden=!enabled||active!==playlistIndex;
  if(!shelf.hidden)emit('playlistShelf',shelf);
  if(settings.hidden)closePicker();
  else layout.setValue(videos.classList.contains('list')?'list':'tiles');
  library.classList.toggle('blades',enabled);
  library.classList.toggle('folderBlade',enabled&&active===1);
  if(enabled)library.dataset.blade=tabs[active].dataset.blade;
  else delete library.dataset.blade;
  tabs.forEach(function(b,n){
   b.hidden=!enabled;b.style.order=n<=active?n-tabs.length:n+2;
   b.setAttribute('aria-pressed',String(n===active));
   b.classList.toggle('onRight',n>active);
  });
  if(enabled&&previous!==active){
   content.classList.remove('slideIn');
   content.style.setProperty('--shift',previous<active?'5%':'-5%');
   void content.offsetWidth;
   content.classList.add('slideIn');
  }
 }
 function enter(){
  if(active===playlistIndex){
   var first=shelf.querySelector('button');
   if(first)first.focus();
   return;
  }
  if(active===settingsIndex){
   if(source){closePicker();return}
   (selectedQuality()||controls.querySelector('button:not([hidden])')||exit).focus();return;
  }
  if(active===1&&mobile()){showTree();return}
  var folder=active===1&&(dirs[path]||$('folders').querySelector('.folder'));
  var target=folder||lastCard||videos.firstChild||$('tiles');
  if(target.parentNode===videos)lastCard=target;
  focusCard(target);
 }
 function switchTo(i){
  if(drawer())hideTree();
  // Settings overlays the current directory without changing its history or scroll.
  var target=i===2?continuing:i===1&&path!==continuing?path:'';
  paint(i);
  if(i!==settingsIndex&&i!==playlistIndex&&target!==path)navigate(target);
  tabs[i].focus();
 }
 function setEnabled(on){
  enabled=on;
  try{
   localStorage.setItem(key,enabled?'on':'off');
   if(!enabled)localStorage.removeItem(profile.key);
  }catch(e){}
  emit('themeProfile',enabled?profile:null);
  paint(path===continuing?2:path?1:0);
  if(enabled)tabs[active].focus();
  else $('appearance').focus();
  fill();
 }
 function settingsKey(k,el){
  if(k==='Back'){
   if(source)closePicker();else tabs[settingsIndex].focus();
   return true;
  }
  if(k==='Enter'&&settings.contains(el)){el.click();return true}
  if(!/^Arrow/.test(k)&&k!=='Tab')return false;
  var items=Array.prototype.filter.call((source?picker:body).querySelectorAll('button'),function(b){return b.offsetWidth});
  var i=items.indexOf(el);
  if(i<0){(items[0]||tabs[settingsIndex]).focus();return true}
  var step=k==='ArrowUp'||k==='ArrowLeft'?-1:1;
  var next=items[i+step];
  // Use the rendered rows so a narrow screen and a TV follow the same rules.
  if(k==='ArrowUp'||k==='ArrowDown'){
   var center=el.offsetLeft+el.offsetWidth/2,distance=Infinity,top;
   next=null;
   for(i+=step;items[i];i+=step){
    var b=items[i];
    if(b.offsetTop===el.offsetTop)continue;
    if(top!==undefined&&top!==b.offsetTop)break;
    top=b.offsetTop;
    var d=Math.abs(b.offsetLeft+b.offsetWidth/2-center);
    if(d<distance){distance=d;next=b}
   }
   if(next&&presets.contains(next)&&!presets.contains(el))next=selectedQuality();
  }
  (next||(source?cancel:tabs[settingsIndex])).focus();
  return true;
 }
 [['videos','Все видео'],['folders','Папки'],['resume','Продолжить'],['playlists','Плейлисты'],['settings','Настройки']].forEach(function(section,i){
  var b=element('button','bladeTab',library);
  b.dataset.blade=section[0];
  b.title=section[1];b.setAttribute('aria-label',b.title);
  element('span','',b).textContent=b.title;
  b.onclick=function(){if(active===i)enter();else switchTo(i)};
  tabs.push(b);
 });
 paint(0);
 library.addEventListener('focusin',function(e){
  guide.classList.toggle('visible',enabled&&tabs.indexOf(e.target)>=0);
 });
 modules.push({
  qualityOptions:qualityOptions,
  trackLanguages:trackLanguages,
  defaultTracks:function(defaults){
   if(!enabled||!audio)return;
   if(audio.value!=='auto')defaults.audio=audio.value;
   if(subtitles.value!=='off')defaults.subs=subtitles.value;
  },
  manualAdvance:function(){return enabled&&advance.value==='ask'},
  defaultHdr:function(preset){if(enabled&&!hdr.hidden)preset.mode=hdr.value},
  defaultBuffer:function(preset){
   if(enabled&&!buffer.hidden&&buffer.value!=='server')
    preset.buffer=buffer.value==='auto'?0:Number(buffer.value.slice(1));
  },
  catalog:function(){
   var focused=presets.contains(document.activeElement);
   var current=source||document.activeElement;
   if(!ff&&(current===buffer||current===hdr)){closePicker();focused=true}
   hdr.hidden=buffer.hidden=!ff;
   if(audio){
    if(!ff&&(current===audio||current===subtitles)){closePicker();focused=true}
    audio.hidden=subtitles.hidden=!ff;
   }
   quality.hidden=!ff||!presets.childElementCount;
   if(quality.hidden&&focused)enter();
  },
  defaultQuality:function(preset){if(enabled&&!quality.hidden)preset.height=height},
  appearance:function(options){
   if(!toggle){
    toggle=element('button','',options.container);
    toggle.onclick=function(){options.close();setEnabled(true)};
    toggle.textContent='Blades · Экспериментальный режим';
   }
  },
  directory:function(p){if(enabled)paint(p===continuing?2:p||active===1?1:0)},
  catalogFocus:function(b){
   if(!enabled||detailCard||!player.hidden)return;
   if(active===settingsIndex)return !settings.contains(b)&&tabs.indexOf(b)<0;
   if(active===playlistIndex)return !shelf.contains(b)&&tabs.indexOf(b)<0;
   if(active===1&&b===$('all')){
    // Loading the root after leaving Continue must not steal focus from the tabs.
    if(!drawer()&&document.activeElement===tabs[active])return true;
    focusCard($('folders').querySelector('.folder')||(drawer()?$('dismiss'):tabs[active]));
    return true;
   }
   if(drawer())return;
   if(tabs.indexOf(document.activeElement)>=0&&b.parentNode===videos&&!lastCard){
    lastCard=b;return true;
   }
   if((b===$('all')||b===$('continue')||b===$('menu'))&&!b.offsetWidth){
    tabs[active].focus();return true;
   }
  },
  catalogKey:function(k){
   if(!enabled||drawer())return false;
   var el=document.activeElement,n=tabs.indexOf(el);
   if(n>=0){
    if(k==='ArrowLeft'||k==='ArrowRight')switchTo((n+(k==='ArrowLeft'?-1:1)+tabs.length)%tabs.length);
    else if(k==='ArrowUp'&&active!==settingsIndex)switchTo(settingsIndex);
    else if(k==='Back'&&active===settingsIndex)switchTo(returnTo);
    else if(k==='Enter'&&n!==active)switchTo(n);
    else if(k==='ArrowDown'||k==='Enter')enter();
    else if(k==='Back'&&active!==0)switchTo(0);
    else return false;
    return true;
   }
   if(active===playlistIndex){
    var buttons=Array.prototype.slice.call(shelf.querySelectorAll('button')),at=buttons.indexOf(el);
    if(k==='Enter'&&at>=0)el.click();
    else if(k==='ArrowDown')(buttons[at+1]||el).focus();
    else if(k==='ArrowUp')(buttons[at-1]||tabs[active]).focus();
    else if(k==='ArrowRight')switchTo(settingsIndex);
    else if(k==='ArrowLeft'||k==='Back')tabs[active].focus();
    return true;
   }
   if(active===settingsIndex)return settingsKey(k,el);
   if(k==='ArrowLeft'&&(
    (el.parentNode===videos&&el.indexInGrid%columns()===0&&(active!==1||mobile()||!$('folders').children.length))||
    (el===$('tiles')&&$('back').hidden&&!mobile())||
    (el===$('back')&&!mobile())||el===$('menu')||
    (el.folderPath&&!parentDir(el.folderPath)&&el.group&&el.group.hidden)
   )){
    tabs[active].focus();return true;
   }
   if(k==='ArrowRight'&&el.parentNode===videos&&columns()>1&&
      (el.indexInGrid%columns()===columns()-1||!el.nextElementSibling)){
    switchTo((active+1)%tabs.length);return true;
   }
   if(k==='Back'&&!path&&active===1){switchTo(0);return true}
   return false;
  }
 });
})();
