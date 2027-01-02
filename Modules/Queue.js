// Queue operations use library-relative paths. Only the server resolves a file.
var PlaylistQueue=(function(){
 function defaults(dir){
  return {dir:dir,order:'normal',repeat:'off',fade:'2',recursive:true,watched:true,excluded:[],items:[]};
 }
 function shuffle(items){
  for(var i=items.length-1;i>0;i--){
   var j=Math.floor(Math.random()*(i+1)),item=items[i];
   items[i]=items[j];items[j]=item;
  }
  return items;
 }
 function build(q,folders,sort,watched,preserve){
  var files=[],dates=new Map(),ignored=new Set(q.excluded);
  folders.forEach(function(group){
   var prefix=group[0]?group[0]+'/':'';
   sort(group[1]);
   group[1].forEach(function(entry){
    var full=prefix+entry.name;
    if(ignored.has(full)||(!q.watched&&watched({full:full,entry:entry})))return;
    files.push(full);dates.set(full,entry.stamp);
   });
  });
  if(q.order==='custom'||(q.order==='shuffle'&&preserve)){
   var prior=new Set(q.items),added=files.filter(function(p){return !prior.has(p)});
   return q.items.filter(function(p){return dates.has(p)}).concat(q.order==='shuffle'?shuffle(added):added);
  }
  if(q.order==='reverse')files.reverse();
  if(q.order==='new'||q.order==='old'){
   files.sort(function(a,b){
    var x=dates.get(a),y=dates.get(b);
    return (q.order==='old'?1:-1)*(x.length-y.length||(x<y?-1:x>y?1:0));
   });
  }
  if(q.order==='shuffle')shuffle(files);
  return files;
 }
 function begin(q,index){
  var random=q.order==='random';
  return {index:index===undefined?(random?Math.floor(Math.random()*q.items.length):0):index,
   past:[],time:0,stamp:null};
 }
 // Returns a new cursor so an interrupted request cannot change the active track.
 function step(q,c,delta,automatic){
  var n=q.items.length;
  if(!n)return null;
  if(automatic&&q.repeat==='one')return begin(q,c.index);
  if(q.order==='random'){
   var past=c.past.slice();
   if(delta<0)return past.length?Object.assign(begin(q,past.pop()),{past:past}):null;
   if(past.length+1>=n){
    if(q.repeat!=='all')return null;
    past=[];
   }else past.push(c.index);
   return Object.assign(begin(q),{past:past});
  }
  var index=c.index+delta;
  if((index<0||index>=n)&&q.repeat!=='all')return null;
  return begin(q,(index+n)%n);
 }
 function move(q,from,to){
  if(from===to||to<0||to>=q.items.length)return;
  q.items.splice(to,0,q.items.splice(from,1)[0]);
  q.order='custom';
 }
 return {defaults:defaults,build:build,begin:begin,step:step,move:move};
})();
