// Film auf den Montageseiten: ein Bauteil für alle Seiten, es zieht in die sichtbare Bühne um.
{
 const box=document.createElement('div');box.className='film';box.hidden=true;
 box.innerHTML='<div class="film-bild"><canvas></canvas><svg class="film-linien" aria-hidden="true"></svg><div class="film-marken" aria-hidden="true"></div>'+
  '<div class="film-lupe" aria-hidden="true"><canvas></canvas></div><b class="film-lupe-name" aria-hidden="true"></b><div class="film-kopf"><b class="film-zahl"></b></div><div class="film-wait">Der Film wird aufgebaut …</div></div>';
 const bar=document.createElement('div');bar.className='film-leiste';
 bar.innerHTML='<button type="button" class="film-play"></button><input type="range" min="0" max="1000" value="0" aria-label="Stelle im Film"><button type="button" class="film-tempo" aria-label="Tempo"></button>';
 const choice=document.createElement('button');choice.type='button';choice.className='film-wahl';
 const play=bar.querySelector('.film-play'),range=bar.querySelector('input'),tempo=bar.querySelector('.film-tempo'),wait=box.querySelector('.film-wait'),count=box.querySelector('.film-zahl');
 const calm=matchMedia('(prefers-reduced-motion:reduce)'),HOLD=1.6,LOOPS=3;
 let film=null,broken=false,figure=null,step=null,t=0,on=false,last=0,round=0,seen=true,slow=0;
 const figures=document.querySelectorAll('figure[data-film]');
 const label=()=>{play.textContent=on?'❚❚':'▶';play.setAttribute('aria-label',on?'Film anhalten':'Film abspielen');tempo.textContent=state.tempo===.5?'½×':'1×'};
 const show=dt=>{film.bild(Math.min(1,t/step.s),dt);range.value=Math.min(1,t/step.s)*1000};
 function tick(now){
  if(!on)return;
  const dt=Math.min(100,now-last);last=now;
  if(seen){
   // Langsame Geräte rechnen mit weniger Bildpunkten
   slow=slow*.9+dt*.1;if(slow>48){film.fein(1);slow=0}
   t+=dt/1000*(state.tempo===.5?.5:1);
   if(t>step.s+HOLD){if(++round>=LOOPS){on=false;t=step.s;show(0);label();return}t=0}
   show(dt);
  }
  requestAnimationFrame(tick);
 }
 function run(v){if(v&&!on){on=true;last=performance.now();requestAnimationFrame(tick)}on=v;label()}
 function start(){
  try{
   laden('m3d-three','m3d-netze','m3d-teile','m3d-film','m3d-schritte');
   film=box.film=window.cassettoFilm(window.cassettoDruck,box);
   wait.hidden=true;
  }catch(error){console.warn('Film',error);broken=true}
  attach();
 }
 // Abschnitt zur aktuellen Aufgabe zeigen
 function load(glide){
  const i=Number(figure.dataset.jetzt||0),all=film.filme[figure.dataset.film];
  step=all[i];t=0;round=0;count.textContent='Bild '+(i+1)+' von '+all.length;
  film.canvas.setAttribute('role','img');film.canvas.setAttribute('aria-label',figure.querySelector('.pic:not([hidden]) p').textContent+' Ziehen dreht das Bild, Doppelklick stellt es zurück.');
  film.lade(step,glide);
  if(calm.matches){t=step.s;run(false);show(0)}else{show(0);run(true)}
 }
 function attach(){
  const next=[...figures].find(f=>f.closest('article')===current)||null;
  if(figure)figure.classList.remove('mit-film');
  figure=next;
  if(!figure)return run(false);
  const stage=figure.querySelector('.stage'),flip=stage.querySelector('.flip');
  if(broken){choice.remove();box.remove();bar.remove();return}
  if(state.zeichnung){box.hidden=true;choice.textContent='Film zeigen';stage.prepend(choice);return run(false)}
  choice.textContent='Zeichnung';choice.title='Zeichnung statt Film zeigen';box.querySelector('.film-kopf').append(choice);
  figure.classList.add('mit-film');stage.prepend(box);box.hidden=false;flip.querySelector('.back').after(bar);label();
  if(film)load(false);else if(!attach.once){attach.once=true;requestAnimationFrame(()=>setTimeout(start,30))}
 }
 figures.forEach(f=>f.addEventListener('bild',()=>{if(f===figure&&film&&!state.zeichnung)load(true)}));
 play.onclick=()=>{if(!film)return;if(!on&&t>=step.s){t=0;round=0}run(!on)};
 tempo.onclick=()=>{state.tempo=state.tempo===.5?1:.5;save();label()};
 range.oninput=()=>{if(!film)return;run(false);t=range.value/1000*step.s;show(0)};
 choice.onclick=()=>{state.zeichnung=!state.zeichnung;save();attach()};
 new IntersectionObserver(list=>{seen=list[list.length-1].isIntersecting}).observe(box);
 new ResizeObserver(()=>{if(film&&figure&&step&&!on&&!state.zeichnung)show(0)}).observe(box);
 window.addEventListener('hashchange',()=>setTimeout(attach));
 setTimeout(attach);
}
