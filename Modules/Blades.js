(function(){
 var key='local-media.blades',library=$('library'),enabled=false,active=0,tabs=[],toggle;
 var guide=element('div','bladeGuide',library.querySelector('.content'));
 guide.innerHTML='<span><kbd>← →</kbd> Разделы</span><span><kbd>OK</kbd> Открыть</span><span><kbd>↑</kbd> Оформление</span>';
 try{enabled=localStorage.getItem(key)==='on'}catch(e){}
 var profile={key:key+'.theme',theme:'lime'};
 if(enabled)emit('themeProfile',profile);
 function paint(i){
  var previous=active;active=i;
  library.classList.toggle('blades',enabled);
  library.classList.toggle('folderBlade',enabled&&active===1);
  if(enabled)library.dataset.blade=tabs[active].dataset.blade;
  else delete library.dataset.blade;
  tabs.forEach(function(b,n){
   b.hidden=!enabled;b.style.order=n<=active?n-4:n+2;
   b.setAttribute('aria-pressed',String(n===active));
   b.classList.toggle('onRight',n>active);
  });
  if(enabled&&previous!==active){
   var content=library.querySelector('.content');
   content.classList.remove('slideIn');
   content.style.setProperty('--shift',previous<active?'5%':'-5%');
   void content.offsetWidth;
   content.classList.add('slideIn');
  }
 }
 function enter(){
  if(active===1&&mobile()){showTree();return}
  var folder=active===1&&(dirs[path]||$('folders').querySelector('.folder'));
  var target=folder||lastCard||videos.firstChild||$('tiles');
  if(target.parentNode===videos)lastCard=target;
  focusCard(target);
 }
 function switchTo(i){
  if(drawer())hideTree();
  var target=i===2?continuing:i===1&&path!==continuing?path:'';
  paint(i);
  if(target!==path)navigate(target);
  tabs[i].focus();
 }
 [['videos','Все видео'],['folders','Папки'],['resume','Продолжить']].forEach(function(section,i){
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
  appearance:function(options){
   if(!toggle){
    toggle=element('button','',options.container);
    toggle.onclick=function(){
     enabled=!enabled;
     try{
      localStorage.setItem(key,enabled?'on':'off');
      if(!enabled)localStorage.removeItem(profile.key);
     }catch(e){}
     emit('themeProfile',enabled?profile:null);
     paint(path===continuing?2:path?1:0);
     options.close();
     if(enabled)tabs[active].focus();
     fill();
    };
   }
   toggle.setAttribute('aria-pressed',String(enabled));
   toggle.textContent=enabled?'Blades · Вернуть обычный каталог':'Blades · Экспериментальный режим';
  },
  directory:function(p){if(enabled)paint(p===continuing?2:p||active===1?1:0)},
  catalogFocus:function(b){
   if(!enabled||detailCard||!player.hidden)return;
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
    if(k==='ArrowLeft'||k==='ArrowRight')switchTo((n+(k==='ArrowLeft'?2:1))%3);
    else if(k==='ArrowUp')$('appearance').focus();
    else if(k==='ArrowDown'||k==='Enter')enter();
    else if(k==='Back'&&active!==0)switchTo(0);
    else return false;
    return true;
   }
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
    switchTo((active+1)%3);return true;
   }
   if(k==='Back'&&!path&&active===1){switchTo(0);return true}
   return false;
  }
 });
})();
