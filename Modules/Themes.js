(function(){
 var defaultKey='local-media.theme',key=defaultKey,root=document.documentElement;
 var colors=['accent','canvas','surface','glow','raised','selected','muted','ink'];
 // Stable IDs keep a saved choice independent of display order.
 var palettes=[
  ['mint','Мята','69efc5 0b1018 121d28 162b32 243442 21453f 9eafbf f5f8fc'],
  ['olive','Старый Steam','e1cd89 343d32 4b5845 596650 606e57 313c2d ccd3ba f4f4e7'],
  ['lime','Лайм 360','b9f551 182521 25372d 4d712b 425541 385929 d0dfc7 f9fff3'],
  ['sakura','Сакура','ffadcf 21131f 361f31 58293e 4b2b42 66314a deb8ce fff2fa'],
  ['blue','Кобальт','87ccff 091428 132540 173d6a 253f60 1a4874 b2c9e6 ecf6ff'],
  ['ember','Янтарь','ffcb74 1c1510 31251d 523521 483427 624120 ddc4a8 fff7eb'],
  ['violet','Неон','d7a2ff 120e24 22193b 412067 3d275b 512777 ccbbe8 f8f1ff'],
  ['graphite','Графит','eceef0 101112 1d1f22 303236 323539 404347 bfc4ca f8f8f8'],
  ['ruby','Рубин','ff8982 1d1014 311b21 581d29 49272c 63232c e7b9b6 fff1f1'],
  ['ocean','Океан','68ebff 03171e 082d39 064458 124454 105463 a1cfda ebfcff']
 ];
 var selected=0,regular=0;
 function loadTheme(fallback){
  var saved;
  try{saved=localStorage.getItem(key)}catch(e){}
  selected=fallback;
  palettes.forEach(function(p,i){if(p[0]===saved)selected=i});
 }
 function apply(i){
  var palette=palettes[i],values=palette[2].split(' ');
  root.dataset.theme=palette[0];
  colors.forEach(function(name,n){root.style.setProperty('--'+name,'#'+values[n])});
 }
 loadTheme(0);apply(selected);
 var open=element('button','pill',$('refresh').parentNode);
 open.id='appearance';open.title='Оформление';open.setAttribute('aria-label',open.title);
 open.setAttribute('aria-haspopup','dialog');open.setAttribute('aria-expanded','false');
 open.innerHTML='<svg viewBox="0 0 24 24"><path d="M12 3a9 9 0 1 0 0 18c2 0 2.6-1.6 1.5-3-1.3-1.8-.1-3.5 2-3.5H18c5.8 0 4.1-11.5-6-11.5Z"/><g fill="currentColor" stroke="none"><circle cx="7" cy="12" r="1.5"/><circle cx="10" cy="7.5" r="1.5"/><circle cx="15.5" cy="8" r="1.5"/></g></svg>';
 open.parentNode.insertBefore(open,$('refresh'));
 var shade=element('div','',$('library'));shade.id='appearanceShade';shade.hidden=true;
 var box=element('section','',shade);box.id='appearancePanel';box.setAttribute('role','dialog');
 box.setAttribute('aria-modal','true');box.setAttribute('aria-label','Оформление');
 var top=element('div','panelTitle',box);
 element('h2','',top).textContent='Оформление';
 var close=element('button','',top);close.textContent='×';close.setAttribute('aria-label','Закрыть');
 var grid=element('div','themes',box);
 var buttons=palettes.map(function(p,i){
  var b=element('button','',grid);
  var swatch=element('i','',b),c=p[2].split(' ');
  swatch.style.background='linear-gradient(120deg,#'+c[0]+' 49%,#'+c[3]+' 51%)';
  element('span','',b).textContent=p[1];
  b.onfocus=function(){apply(i)};
  b.onclick=function(){
   selected=i;
   try{localStorage.setItem(key,p[0])}catch(e){}
   if(grid.parentNode===box)dismiss();
   else{apply(selected);markSelection()}
  };
  return b;
 });
 var extras=element('div','appearanceExtras',box);
 element('div','themeHint',box).textContent='Стрелки — примерить  ·  OK — выбрать  ·  Назад — отменить';
 function markSelection(){
  buttons.forEach(function(b,i){b.setAttribute('aria-pressed',String(i===selected))});
 }
 grid.addEventListener('focusout',function(e){
  if(!grid.contains(e.relatedTarget))apply(selected);
 });
 function dismiss(){
  apply(selected);shade.hidden=true;open.setAttribute('aria-expanded','false');open.focus();
 }
 open.onclick=function(){
  markSelection();
  emit('appearance',{container:extras,close:dismiss});
  shade.hidden=false;open.setAttribute('aria-expanded','true');buttons[selected].focus();
 };
 close.onclick=dismiss;
 shade.onclick=function(e){if(e.target===shade)dismiss()};
 window.addEventListener('popstate',function(){if(!shade.hidden)dismiss()});
 modules.push({
  themeProfile:function(profile){
   if(key===defaultKey)regular=selected;
   if(profile){
    key=profile.key;
    var preset=palettes.findIndex(function(p){return p[0]===profile.theme});
    loadTheme(Math.max(0,preset));
   }else{
    key=defaultKey;selected=regular;
   }
   // An optional layout can host the same palette in its own settings page.
   open.hidden=!!(profile&&profile.container);
   if(open.hidden)profile.container.appendChild(grid);
   else box.insertBefore(grid,extras);
   markSelection();
   apply(selected);
  },
  catalogFocus:function(b){return !shade.hidden&&!box.contains(b)},
  catalogKey:function(k){
   if(shade.hidden)return false;
   var all=Array.prototype.slice.call(box.querySelectorAll('button')),i=all.indexOf(document.activeElement);
   if(k==='Back')dismiss();
   else if(k==='Enter'&&i>=0)all[i].click();
   else if(k==='Tab'||/^Arrow/.test(k)){
    var step=k==='ArrowUp'?-2:k==='ArrowDown'?2:k==='ArrowLeft'?-1:1;
    var to=i+step;
    if(i===0&&step>0)to=1;
    if(i===0&&step<0)to=all.length-1;
    if(i===all.length-1&&step>0)to=0;
    all[Math.max(0,Math.min(to,all.length-1))].focus();
   }
   return true;
  }
 });
})();
