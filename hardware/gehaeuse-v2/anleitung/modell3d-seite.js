// 3D-Modell auf der Titelseite: Bibliothek, Netze und Bilder startet erst der erste Klick.
const geladen=new Set();
function laden(...ids){
 for(const id of ids){
  if(geladen.has(id))continue;
  const s=document.createElement('script');s.textContent=byId(id).textContent;document.head.append(s);s.remove();geladen.add(id);
 }
}
{
 const box=document.querySelector('.m3d'),drawing=box.parentNode.querySelector('.drawing'),big=byId('m3d-gross');
 const views=document.querySelectorAll('.m3d-switch button'),wait=box.querySelector('.m3d-wait'),home=box.parentNode,full=box.querySelector('.m3d-full');
 let model=null;
 function start(){
  try{
   const screens=JSON.parse(byId('m3d-schirme').textContent);
   screens.forEach(s=>{if(s.bild)box.querySelector('[data-screen="'+s.id+'"] img').src=s.bild});
   laden('m3d-three','m3d-netze','m3d-teile','m3d-ansicht');
   model=window.cassettoModell(box,window.cassettoDruck,screens,number=>openParts('partlist',number));
   wait.hidden=true;
  }catch(error){
   console.warn('3D-Modell',error);
   wait.textContent='Dieser Browser zeigt kein 3D. In Safari oder Chrome geöffnet geht es.';
   box.querySelector('.m3d-controls').hidden=true;
  }
 }
 function choose(view,store=true){
  const on=view==='modell';
  views.forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.view===view)));
  box.hidden=!on;drawing.toggleAttribute('hidden',on);
  if(store){state.view=view;save()}
  if(on&&!model)requestAnimationFrame(()=>setTimeout(start,30));
 }
 views.forEach(b=>b.onclick=()=>choose(b.dataset.view));
 full.onclick=()=>{
  if(big.open)return big.close();
  big.append(box);big.showModal();full.textContent='Schließen ×';
 };
 big.addEventListener('close',()=>{home.append(box);full.textContent='Vollbild';full.focus({preventScroll:true})});
 window.addEventListener('hashchange',()=>{if(big.open)big.close()});
 if(state.view==='modell')choose('modell',false);
}
