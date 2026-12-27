(function(){
 var button=document.createElement('button'), menu=document.createElement('div'), text=document.createElement('div');
 button.id='tracks';button.className='pill';button.textContent='Дорожки';button.hidden=true;
 button.setAttribute('aria-label','Звук и субтитры');
 $('mode').parentNode.insertBefore(button,$('mode'));
 menu.id='trackMenu';menu.className='choices';menu.hidden=true;menu.setAttribute('role','dialog');menu.setAttribute('aria-label','Звук и субтитры');
 text.id='captions';player.appendChild(text);player.appendChild(menu);
 var sound=[],subs=[],audio=0,sub=-1,lines=[],generation=0,chosenAudio,chosenSub;
 var remembered=Object.create(null),preference=null,storageKey='',picked=false,matched=false;
 var initial=$('initialAudio'),initialIndex=-1;
 var initialSubs=$('initialSubs'),initialSub=null,subPreference=null,subPicked=false;
 var languages={rus:'Русский',eng:'Английский',jpn:'Японский',ukr:'Украинский',fra:'Французский',
  deu:'Немецкий',spa:'Испанский',ita:'Итальянский',kor:'Корейский',zho:'Китайский'};
 emit('trackLanguages',languages);
 function describe(track){
  var language=(track.language||'').toLowerCase().split(/[-_]/)[0];
  var aliases={ru:'rus',russian:'rus','рус':'rus','русский':'rus','русская':'rus',
   en:'eng',english:'eng','английский':'eng',uk:'ukr',ja:'jpn',jp:'jpn',japanese:'jpn',fr:'fra',fre:'fra',de:'deu',ger:'deu',es:'spa',it:'ita',zh:'zho',chi:'zho',ko:'kor'};
  language=aliases[language]||language;
  if(language==='und'||language==='mul'||language==='zxx')language='';
  var words=(track.title||'').toLowerCase().split(/[^a-zа-яё0-9]+/).filter(function(word){
   if(!word)return false;
   var code=aliases[word]||word;
   if(Object.prototype.hasOwnProperty.call(languages,code)){
    if(!language)language=code;
    return false;
   }
   return true;
  });
  return {lang:language,title:words.join(' ')};
 }
 function readPreference(key){
  try{return JSON.parse(localStorage.getItem(key))||remembered[key]||null}
  catch(e){return remembered[key]||null}
 }
 // A choice made for this series takes priority over device defaults.
 function preferences(full){
  var defaults={};
  emit('defaultTracks',defaults);
  var audio=readPreference('local-media.audio.'+seriesKey(full));
  var captions=readPreference(subtitleKey(full));
  if(!audio&&defaults.audio)audio={lang:defaults.audio};
  if(!captions&&defaults.subs)captions={lang:defaults.subs,forced:false};
  return {audio:audio,subs:captions&&captions.off?null:captions};
 }
 function bestMatch(tracks,preference){
  if(!preference)return -1;
  if(preference.bare){
   var matches=tracks.filter(function(track){
    return track.external&&!track.title&&preference.forced===!!track.forced;
   });
   return matches.length===1?matches[0].id:-1;
  }
  // Only infer a nameless subtitle when it is the sole track in both episodes.
  if(preference.onlyTrack){
   if(tracks.length!==1||preference.forced!==!!tracks[0].forced)return -1;
   var single=describe(tracks[0]);
   return !single.lang&&!single.title?0:-1;
  }
  var best=-1,score=0;
  tracks.forEach(function(track,i){
   if(preference.forced!==undefined&&preference.forced!==!!track.forced)return;
   var candidate=describe(track);
   if(preference.lang&&candidate.lang&&preference.lang!==candidate.lang)return;
   var value=(preference.lang&&preference.lang===candidate.lang?1:0)+
    (preference.title&&preference.title===candidate.title?2:0);
   if(value&&preference.external===!!track.external)value+=0.5;
   if(value>score){best=i;score=value}
  });
  return best;
 }
 function savePreference(key,value){
  remembered[key]=value;
  try{
   if(value)localStorage.setItem(key,JSON.stringify(value));
   else localStorage.removeItem(key);
  }catch(e){}
 }
 function remember(index){
  var choice=describe(sound[index]);
  // An unlabelled track number does not identify a language across episodes.
  preference=choice.lang||choice.title?choice:null;
  savePreference(storageKey,preference);
 }
 function subtitleKey(full){
  // Standalone films in the same folder should not share subtitle settings.
  return 'local-media.subtitles.'+(episode(full.split('/').pop())?seriesKey(full):JSON.stringify([full]));
 }
 function rememberSub(index){
  var track=subs[index];
  subPreference=track?describe(track):null;
  if(track){
   subPreference.forced=!!track.forced;
   subPreference.external=!!track.external;
   // A bare Movie.srt has no labels, even if the movie also has embedded tracks.
   if(track.external&&!subPreference.title&&!subPreference.lang)subPreference.bare=true;
   subPreference.onlyTrack=!track.external&&subs.length===1&&!subPreference.title&&!subPreference.lang;
  }
  savePreference(subtitleKey(file),subPreference||{off:true});
 }
 function label(track){
  var desc=describe(track),lang=desc.lang;
  return [languages[lang]||(lang&&lang!=='und'?lang:'Дорожка '+(track.id+1)),lang&&!desc.title?'':track.title,
   track.codec.toUpperCase(),track.external?'Внешняя':'',track.forced?'Форсированные':''].filter(Boolean).join(' · ');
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
     if(tracks===sound){chosenAudio=index;picked=true}
     else{chosenSub=index;subPicked=true}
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
  if(picked){remember(chosenAudio);matched=true;restart=restart||!pc}
  if(subPicked)rememberSub(chosenSub);
  var reload=sub!==chosenSub;
  audio=chosenAudio;sub=chosenSub;hide();
  if(reload)loadText();
  if(restart)start(true,now(),v.paused&&!v.error);
 }
 button.onclick=function(){
  if(!menu.hidden){hide();return}
  picked=subPicked=false;chosenAudio=audio;chosenSub=sub;draw();menu.hidden=false;show();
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
  sound=[];subs=[];audio=0;sub=-1;matched=picked=subPicked=false;preference=subPreference=null;
 }
 player.addEventListener('click',function(e){
  if(!menu.hidden&&!menu.contains(e.target)&&e.target!==button){
   e.stopPropagation();hide();
  }
 },true);
 function needsAudio(){return !!(sound[audio]&&(sound[audio].external||audio>0||(matched&&sound.length>1)))}
 modules.push({
  details:function(card){
   initial.hidden=initialSubs.hidden=!ff;
   if(!ff)return;
   [initial,initialSubs].forEach(function(b){
    b.disabled=true;b.choice=0;b.title='';b.changed=false;
    b.querySelector('strong').textContent='Загрузка…';
   });
   var request=card.infoRequest;
   request.then(function(info){
    if(card!==detailCard||card.infoRequest!==request)return;
    var pref=preferences(card.full);
    initialSubs.hidden=!info.subs.length;
    if(info.subs.length){
     var index=bestMatch(info.subs,pref.subs);
     initialSubs.disabled=false;
     configureSetting(initialSubs,'Субтитры','Выбор запомнится для следующих серий',
      ['Выключены'].concat(info.subs.map(label)),index+1);
    }
    var tracks=info.sound;
    if(tracks.length<2){initial.hidden=true;return}
    var preferred=bestMatch(tracks,pref.audio);
    var auto=preferred<0?'Авто':'Авто · '+label(tracks[preferred]);
    initial.disabled=false;
    configureSetting(initial,'Звуковая дорожка','Выбор запомнится для следующих серий',
     [auto].concat(tracks.map(label)));
   }).catch(function(){
    if(card===detailCard&&card.infoRequest===request){initial.hidden=initialSubs.hidden=true;card.infoRequest=null}
   });
  },
  startOptions:function(){
   initialIndex=initial.hidden||initial.disabled?-1:initial.choice-1;
   // An absent track must not overwrite the preference for a later episode.
   initialSub=!initialSubs.hidden&&initialSubs.changed?initialSubs.choice-1:null;
  },
  open:function(){
   reset();
   storageKey='local-media.audio.'+seriesKey(file);
   var pref=preferences(file);
   preference=pref.audio;
   subPreference=pref.subs;
  },
  waitForTracks:function(){return initialIndex>=0||!!preference||initialSub!==null||!!subPreference},
  needsAudio:needsAudio,
  close:function(){initialIndex=-1;initialSub=null;reset()},time:render,
  metadata:function(info){
   sound=info.sound;subs=info.subs;
   var index=bestMatch(sound,preference);
   if(initialIndex>=0&&sound[initialIndex]){
    index=initialIndex;remember(index);
   }
   initialIndex=-1;
   if(index>=0){audio=index;matched=true}
   sub=bestMatch(subs,subPreference);
   if(initialSub!==null&&(initialSub===-1||subs[initialSub])){
    sub=initialSub;rememberSub(sub);
   }
   initialSub=null;
   if(sub>=0)loadText();
   button.hidden=sound.length<2&&!subs.length&&!(sound[0]&&sound[0].external);
  },
  prepare:function(opts){
   if(needsAudio()){opts.query+='&audio='+audio;opts.pc=opts.locked=true}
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
