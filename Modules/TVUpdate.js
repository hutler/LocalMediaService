(function(){
 var client=/ LocalMediaTV\/(\d+)\b/.exec(navigator.userAgent);
 if(!client)return;
 var installed=Number(client[1]),button=$('tvUpdate'),help=$('tvHelp'),sequence=0;
 function check(){
  var id=++sequence;
  fetch('/LocalMediaTV.apk',{method:'HEAD',cache:'no-store',redirect:'error'}).then(function(r){
   if(id!==sequence||!r.ok)return;
   var code=Number(r.headers.get('X-LocalMediaTV-Code'));
   var name=r.headers.get('X-LocalMediaTV-Version')||'';
   var available=code>installed&&/^[0-9]{1,6}(\.[0-9]{1,6}){1,3}$/.test(name);
   if(!available&&document.activeElement===button)focusCard($('refresh'));
   button.hidden=!available;
   help.hidden=true;
   if(available)button.lastChild.textContent='Обновить приложение · '+name;
  }).catch(function(){});
 }
 button.onclick=function(){
  if(button.hidden||!player.hidden)return;
  if(installed>=4){
   // Intercepted only in the main frame of the TV client. Never pass an APK URL.
   location.assign('/update-tv');
  }else{
   help.textContent='Для первого обновления откройте '+location.origin+
    ' в браузере телевизора, выберите «Android TV · Скачать APK» и установите поверх текущего приложения.';
   help.hidden=!help.hidden;
  }
 };
 $('refresh').addEventListener('click',check);
 document.addEventListener('visibilitychange',function(){if(!document.hidden)check()});
 check();
})();
