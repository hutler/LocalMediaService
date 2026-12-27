(function(){
 // TVs that send only pointer events still select the card under the cursor.
 var previous;
 document.addEventListener('mousemove',function(e){
  var b=e.target.closest&&e.target.closest('button');
  if(b===previous&&b===document.activeElement)return;
  previous=b;
  if(!b||b.disabled||b.hidden||b===$('play'))return;
  if(player.hidden&&$('library').contains(b))focusCard(b);
  else if(!player.hidden&&player.contains(b))b.focus({preventScroll:true});
 });
})();
