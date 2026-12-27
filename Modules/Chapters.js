(function(){
 var button=document.createElement('button'),menu=document.createElement('div');
 var marks=document.createElement('div'),label=document.createElement('span');
 var chapters=[],selected=-1;
 button.id='chapters';button.className='pill';button.textContent='Главы';button.hidden=true;
 button.setAttribute('aria-label','Выбор главы');
 $('fullscreen').parentNode.insertBefore(button,$('fullscreen'));
 menu.className='choices';menu.id='chapterMenu';menu.hidden=true;
 menu.setAttribute('role','dialog');menu.setAttribute('aria-label','Главы');
 player.appendChild(menu);
 marks.id='chapterMarks';marks.setAttribute('aria-hidden','true');
 label.id='chapterLabel';label.className='name';
 $('seekWrap').appendChild(marks);$('seekWrap').appendChild(label);

 function reset(){
  chapters=[];selected=-1;
  button.hidden=menu.hidden=true;
  label.textContent=marks.textContent=menu.textContent='';
 }
 function name(i){return chapters[i].title||'Глава '+(i+1)}
 function position(t){
  if(!chapters.length)return;
  var lo=0,hi=chapters.length;
  while(lo<hi){var mid=(lo+hi)>>1;if(chapters[mid].start<=t)lo=mid+1;else hi=mid}
  if(selected===lo-1)return;
  selected=lo-1;
  label.textContent=selected<0?'':name(selected);
 }
 function hide(){menu.hidden=true;$('play').focus();show()}
 function open(){
  if(!chapters.length)return;
  menu.textContent='';
  var h=document.createElement('h2');h.textContent='Главы';menu.appendChild(h);
  chapters.forEach(function(chapter,i){
   var row=document.createElement('button'),stamp=document.createElement('span');
   stamp.textContent=clock(chapter.start);
   row.appendChild(stamp);row.appendChild(document.createTextNode(name(i)));
   row.setAttribute('aria-pressed',String(i===selected));
   row.onclick=function(){hide();jump(chapter.start)};
   menu.appendChild(row);
  });
  menu.hidden=false;show();
  menu.children[Math.max(0,selected)+1].focus();
 }
 button.onclick=function(){if(menu.hidden)open();else hide()};
 player.addEventListener('click',function(e){
  if(!menu.hidden&&!menu.contains(e.target)&&e.target!==button){
   e.stopPropagation();hide();
  }
 },true);
 modules.push({
  open:reset,close:reset,position:position,
  metadata:function(info){
   if(!info.chapters||!info.chapters.length||!info.duration)return;
   chapters=info.chapters;
   chapters.forEach(function(chapter){
    if(!chapter.start)return;
    var mark=document.createElement('i');
    mark.style.left=(100*chapter.start/info.duration)+'%';
    marks.appendChild(mark);
   });
   button.hidden=false;position(now());hint();
  },
  busy:function(){return !menu.hidden},
  key:function(key){
   if(!chapters.length)return false;
   if(menu.hidden){
    if(key!=='ArrowDown'||document.activeElement!==$('play'))return false;
    open();return true;
   }
   var rows=menu.querySelectorAll('button'),index=Array.prototype.indexOf.call(rows,document.activeElement);
   if(key==='Back'||key==='ArrowLeft')hide();
   else if(key==='Enter'&&index>=0)rows[index].click();
   else if(key==='ArrowUp'||key==='ArrowDown'){
    var next=index+(key==='ArrowUp'?-1:1);
    rows[(next+rows.length)%rows.length].focus();
   }else if(key==='ArrowRight')return true;
   else return false;
   return true;
  }
 });
})();
