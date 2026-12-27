(function(){
 var button=document.createElement('button'), menu=document.createElement('div'), text=document.createElement('div');
 button.id='tracks';button.className='pill';button.textContent='Дорожки';button.hidden=true;
 button.setAttribute('aria-label','Звук и субтитры');
 $('mode').parentNode.insertBefore(button,$('mode'));
 menu.id='trackMenu';menu.className='choices';menu.hidden=true;menu.setAttribute('role','dialog');menu.setAttribute('aria-label','Звук и субтитры');
 text.id='captions';player.appendChild(text);player.appendChild(menu);
 var sound=[],subs=[],audio=0,sub=-1,lines=[],generation=0,chosenAudio,chosenSub;
 var languages={rus:'Русский',eng:'Английский',ukr:'Украинский',fra:'Французский',fre:'Французский',
  deu:'Немецкий',ger:'Немецкий',spa:'Испанский',jpn:'Японский',ita:'Итальянский',kor:'Корейский',chi:'Китайский',zho:'Китайский'};
 function label(track){
  var lang=track.language;
  return [languages[lang]||(lang&&lang!=='und'?lang:'Дорожка '+(track.id+1)),track.title,
   track.codec.toUpperCase(),track.forced?'Форсированные':''].filter(Boolean).join(' · ');
 }
 function draw(){
  menu.innerHTML='';
  function group(title,tracks,value){
   if(!tracks.length)return;
   var heading=document.createElement('h2');heading.textContent=title;menu.appendChild(heading);
   function row(index,name){
    var b=document.createElement('button');
    b.setAttribute('aria-pressed',String(index===value));
    b.textContent=(index===value?'✓  ':'')+name;
    b.onclick=function(){
     if(tracks===sound)chosenAudio=index;else chosenSub=index;
     var i=Array.prototype.indexOf.call(menu.querySelectorAll('button'),b);
     draw();menu.querySelectorAll('button')[i].focus();
    };
    menu.appendChild(b);
   }
   if(tracks===subs)row(-1,'Выключены');
   tracks.forEach(function(track){row(track.id,label(track))});
  }
  group('Звук',sound,chosenAudio);
  group('Субтитры',subs,chosenSub);
  var done=document.createElement('button');done.className='finish';done.textContent='Готово';
  done.onclick=apply;menu.appendChild(done);
 }
 function hide(){menu.hidden=true;$('play').focus();show()}
 function bitmap(i){return subs[i]&&subs[i].bitmap}
 function apply(){
  var restart=audio!==chosenAudio||(sub!==chosenSub&&(bitmap(sub)||bitmap(chosenSub)));
  var reload=sub!==chosenSub;
  audio=chosenAudio;sub=chosenSub;hide();
  if(reload)loadText();
  if(restart)start(true,now(),v.paused&&!v.error);
 }
 button.onclick=function(){
  if(!menu.hidden){hide();return}
  chosenAudio=audio;chosenSub=sub;draw();menu.hidden=false;show();
  (menu.querySelector('[aria-pressed=true]')||menu.firstChild).focus();
 };
 function stamp(t){return t.split(':').reduce(function(sum,n){return sum*60+Number(n)},0)}
 // Cues use the original file clock, including after a server-side seek.
 function render(t){
  if(!lines.length)return;
  var lo=0,hi=lines.length;
  while(lo<hi){var mid=(lo+hi)>>1;if(lines[mid].from<=t)lo=mid+1;else hi=mid}
  var current=[];
  for(var i=lo-1;i>=0&&lines[i].until>t;i--)if(lines[i].to>t)current.unshift(lines[i].body);
  var value=current.join('\n');
  if(text.textContent!==value)text.textContent=value;
 }
 function loadText(){
  var id=++generation;lines=[];text.textContent='';
  if(sub<0||bitmap(sub))return;
  text.textContent='Загрузка субтитров…';
  fetch(api('captions',file)+'&s='+sub).then(function(r){if(!r.ok)throw Error();return r.text()})
   .then(function(data){
    if(id!==generation)return;
    var until=0;
    data.replace(/\r/g,'').split(/\n\n+/).forEach(function(block){
     var m=block.match(/([\d:.]+) --> ([\d:.]+)[^\n]*\n([\s\S]*)/);
     if(!m)return;
     var body=m[3].replace(/<[^>]+>/g,'').replace(/&lt;/g,'<').replace(/&gt;/g,'>').replace(/&amp;/g,'&');
     until=Math.max(until,stamp(m[2]));
     lines.push({from:stamp(m[1]),to:stamp(m[2]),body:body,until:until});
    });
    text.textContent='';if(!lines.length)throw Error();render(now());
   }).catch(function(){if(id===generation)text.textContent='Не удалось загрузить субтитры'});
 }
 function reset(){
  generation++;lines=[];text.textContent='';menu.hidden=button.hidden=true;
  sound=[];subs=[];audio=0;sub=-1;
 }
 player.addEventListener('click',function(e){
  if(!menu.hidden&&!menu.contains(e.target)&&e.target!==button){
   e.stopPropagation();hide();
  }
 },true);
 modules.push({
  open:reset,close:reset,time:render,
  metadata:function(info){
   sound=info.sound;subs=info.subs;
   button.hidden=sound.length<2&&!subs.length;
  },
  prepare:function(opts){
   if(audio>0){opts.query+='&audio='+audio;opts.pc=opts.locked=true}
   if(bitmap(sub)){opts.query+='&overlay='+sub;opts.pc=opts.locked=true}
  },
  busy:function(){return !menu.hidden},
  key:function(key){
   if(menu.hidden)return false;
   var buttons=menu.querySelectorAll('button'),i=Array.prototype.indexOf.call(buttons,document.activeElement);
   if(key==='Back')hide();
   else if(key==='Enter'&&i>=0)buttons[i].click();
   else if(key==='ArrowUp'||key==='ArrowDown'){
    var next=i+(key==='ArrowUp'?-1:1);
    buttons[(next+buttons.length)%buttons.length].focus();
   }else if(key==='ArrowRight')buttons[buttons.length-1].focus();
   else if(key==='ArrowLeft')hide();
   else return false;
   return true;
  }
 });
})();
