(function(){
 var key='local-media.blades',library=$('library'),enabled=false,active=0,tabs=[],toggle;
 var content=library.querySelector('.content'),settingsIndex=3,returnTo=0;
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
 element('h3','',body).textContent='Цветовая тема';
 var themes=element('div','',body);
 var exit=element('button','bladeExit',body);
 exit.innerHTML=icon('back')+'Вернуть обычный каталог';
 exit.onclick=function(){setEnabled(false)};
 var help=element('div','bladeHelp',settings);
 help.innerHTML='<span><kbd>OK</kbd> Выбрать</span><span><kbd>Назад</kbd> К вкладкам</span>';
 try{enabled=localStorage.getItem(key)==='on'}catch(e){}
 var profile={key:key+'.theme',theme:'lime',container:themes};
 if(enabled)emit('themeProfile',profile);
 function paint(i){
  var previous=active;active=i;
  if(i===settingsIndex&&previous!==i)returnTo=previous;
  settings.hidden=!enabled||active!==settingsIndex;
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
  if(active===settingsIndex){
   (selectedQuality()||themes.querySelector('[aria-pressed=true]')||exit).focus();return;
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
  if(i!==settingsIndex&&target!==path)navigate(target);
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
  if(k==='Back'){tabs[settingsIndex].focus();return true}
  if(k==='Enter'&&settings.contains(el)){el.click();return true}
  if(!/^Arrow/.test(k)&&k!=='Tab')return false;
  if(presets.contains(el)){
   var next=k==='ArrowLeft'?el.previousElementSibling:el.nextElementSibling;
   if(k==='ArrowUp'||k==='ArrowDown'){
    var up=k==='ArrowUp';
    next=up?tabs[settingsIndex]:themes.querySelector('[aria-pressed=true]');
    if(presets.firstChild.offsetTop!==presets.lastChild.offsetTop){
     var index=Array.prototype.indexOf.call(presets.children,el);
     if(up&&index>=2)next=presets.children[index===2?0:1];
     if(!up&&index<2)next=presets.children[index===0?2:4];
    }
   }
   (next||tabs[settingsIndex]).focus();return true;
  }
  var items=Array.prototype.slice.call(themes.querySelectorAll('button'));
  var last=items.length;items.push(exit);
  var i=items.indexOf(el);
  if(i<0){enter();return true}
  var cols=parseInt(getComputedStyle(settings).getPropertyValue('--theme-columns'),10)||2;
  if(k==='ArrowUp')i=i===last?last-1:i-cols;
  else if(k==='ArrowDown')i=i===last?-1:Math.min(i+cols,last);
  else i+=k==='ArrowLeft'?-1:1;
  (items[i]||(i<0&&selectedQuality())||tabs[settingsIndex]).focus();
  return true;
 }
 [['videos','Все видео'],['folders','Папки'],['resume','Продолжить'],['settings','Настройки']].forEach(function(section,i){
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
  catalog:function(){
   var focused=presets.contains(document.activeElement);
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
