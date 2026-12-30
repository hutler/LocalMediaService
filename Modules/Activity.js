// Only deliberate catalog interactions renew the server lease. No background timer.
window.mediaActivity=(function(){
 var id=Date.now().toString(36)+Math.random().toString(36).slice(2);
 var last=0,pending=null,visible=!document.hidden,hideTimer;
 var toast=document.createElement('div');
 toast.setAttribute('role','status');
 toast.style.cssText='position:fixed;z-index:9999;bottom:6%;left:50%;transform:translateX(-50%);padding:.7em 1.2em;border-radius:.5em;background:#101820ef;color:white;font-size:1.15em;pointer-events:none;text-align:center';
 document.body.appendChild(toast);
 function message(text){
  clearTimeout(hideTimer);toast.hidden=!text;toast.textContent=text;
 }
 message('');
 function request(end,signal){
  var headers={'X-LocalMedia-Activity':id};
  if(end)headers['X-LocalMedia-End']='1';
  return fetch('/awake',{method:'POST',headers:headers,keepalive:end,signal:signal});
 }
 function cancel(){
  if(pending){pending.cancel();pending=null}
  message('');
 }
 function release(){
  if(last||pending)request(true).catch(function(){});
  last=0;cancel();
 }
 function check(job){
  return new Promise(function(resolve){
   var controller=window.AbortController?new AbortController():null;
   var timer=setTimeout(function(){job.cancel()},2200);
   job.cancel=function(){if(controller)controller.abort();resolve(false)};
   request(false,controller?controller.signal:undefined).then(function(r){
    clearTimeout(timer);resolve(r.ok);
   },function(){clearTimeout(timer);resolve(false)});
  });
 }
 async function reconnect(job){
  var deadline=Date.now()+45000,nextWake=0;
  while(pending===job){
   var ok=await check(job);
   if(pending!==job)return false;
   if(ok){last=Date.now();pending=null;message('');return true}
   if(Date.now()>=deadline)break;
   if(v.wakeServer&&Date.now()>=nextWake){v.wakeServer();nextWake=Date.now()+6000}
   message('Ждём подключения к ПК… Назад — отменить');
   await new Promise(function(resolve){
    var timer=setTimeout(resolve,2000);
    job.cancel=function(){clearTimeout(timer);resolve()};
   });
  }
  if(pending===job){
   pending=null;message('ПК недоступен. Проверьте сеть и запуск сервера.');
   hideTimer=setTimeout(function(){message('')},6000);
  }
  return false;
 }
 function ensure(force){
  if(!visible)return Promise.resolve(false);
  if(pending)return pending.promise;
  if(!force&&last&&Date.now()-last>=0&&Date.now()-last<20000)return Promise.resolve(true);
  var job=pending={};
  job.promise=reconnect(job);
  return job.promise;
 }
 function interact(){
  if(player.hidden)ensure(false);
 }
 function focus(active){
  visible=active;
  if(!active)release();
  else interact();
 }
 document.addEventListener('visibilitychange',function(){focus(!document.hidden)});
 window.addEventListener('pagehide',function(){focus(false)});
 window.addEventListener('pageshow',function(){focus(!document.hidden)});
 ['pointerdown','click','wheel'].forEach(function(e){document.addEventListener(e,interact,true)});
 v.addEventListener('playing',release);
 modules.push({returned:interact});
 interact();
 return {
  visible:focus,ensure:ensure,
  key:function(key){
   if(key==='Back'){cancel();return}
   interact();
  },
  wait:function(){return pending?pending.promise:Promise.resolve(true)}
 };
})();
