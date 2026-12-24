/* Offline-Vergleich. Keine Downloads oder Abhängigkeiten von einem lokalen Server. */
(() => {
  'use strict';
  const $ = sel => document.querySelector(sel);
  const items = [
    {id:'A', name:'Höher', data:window.cassettoA,
     intro:'Der Akku liegt unter dem Pi. Der Grundriss bleibt gleich, das Gehäuse wird 38,9 mm höher.',
     note:'3,04 mm zwischen den USB-Steckern. Der rechte Lautsprecher begrenzt die Höhe. Die Zellen liegen tief, der Pi darüber braucht im Wärmetest besondere Aufmerksamkeit.',
     cut:'Querschnitt von vorn'},
    {id:'B', name:'Tiefer', data:window.cassettoB,
     intro:'Der Akku steht hinter dem Display. Die Höhe bleibt gleich, hinten kommen 38,1 mm hinzu.',
     note:'3,04 mm zwischen USV und Ladekabel. Der 5-V-Abgang begrenzt die Tiefe. B steht im Alltag am sichersten. Auf der Front reichen schon 9° Neigung zum Kippen.',
     cut:'Längsschnitt von links'},
    {id:'S', name:'Proportional', data:window.cassettoS,
     intro:'Alle drei Maße wachsen um 22,9 %. Der Akku steht rechts neben dem Pi, das Display sitzt 10 mm weiter links.',
     note:'3,00 mm zwischen den Sensorplätzen. Der USB-A-Stecker bestimmt den Maßstab. S bietet seitlich Platz für den Akku, ist am breitesten und rechts etwas schwerer.',
     cut:'Längsschnitt von rechts'}
  ];
  const poses=['boden','ruecken','front','schnitt'];
  const captions=[
    'Tagsüber zeigt das Display auf der 15°-Schräge nach oben. Das Gitter zeigt nach vorn.',
    'Das Gitter zeigt nach oben, das Display zum Bett. Die Illustration dreht sich um 180°.',
    'Das Gitter liegt unten. Vier Silikonpads halten die Front etwas über dem Tisch.',
    'Gelb markiert die Zellen, Blau die USV-Platine, Rot die Stromleitung. Die Schnittflächen bleiben beim Drehen sichtbar.'
  ];
  const fmt = n => n.toLocaleString('de-DE',{maximumFractionDigits:2});
  const one = n => n.toLocaleString('de-DE',{minimumFractionDigits:1,maximumFractionDigits:1});
  const root='../hardware/gehaeuse-v2/';
  const params=new URLSearchParams(location.search);
  const single=params.get('modell');
  const render=items.some(i=>i.id===single);
  if(render) document.body.classList.add('render');
  const icon = path => '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="'+path+'"/></svg>';
  const expand=icon('M4 10V4h6m4 0h6v6M4 14v6h6m4 0h6v-6');
  const reset=icon('M4 10a8 8 0 1 1 1 7M4 4v6h6');
  for(const item of items){
    const {id,name,intro,data,note}=item;
    const steps=['Boden','Ruecken','Front'].map(k=>data.stability[k]);
    const angles=item.angles=steps.map(s=>s.angle),margins=steps.map(s=>s.margin);
    const mass=Math.round(data.mass),cg=data.cg.map(one).join(' / ');
    const directory=root+id+'/';
    const card=document.createElement('article');
    card.dataset.id=id;
    card.innerHTML=`<div class="stage">
      <div class="title"><h3><span class="badge">${id}</span>${name}</h3>${id==='A'?'<span class="rec">Empfehlung</span>':''}</div>
      <div class="canvas"><canvas tabindex="0" aria-label="Modell ${id}. Mit Ziehen oder Pfeiltasten drehen, mit Plus und Minus zoomen, mit Eingabe zurücksetzen."></canvas></div>
      <div class="tools">
      <button class="icon zoom-out" aria-label="Herauszoomen">${icon('M5 12h14')}</button>
      <button class="icon zoom-in" aria-label="Hineinzoomen">${icon('M5 12h14M12 5v14')}</button>
      <button class="icon reset" title="Ansicht zurücksetzen" aria-label="Ansicht ${id} zurücksetzen">${reset}</button>
      <button class="icon expand" title="Vergrößern" aria-label="Modell ${id} vergrößern">${expand}</button></div></div>
      <div class="copy"><div class="spec"><span>${data.size.map(fmt).join(' × ')} mm</span><small>≈ ${mass} g</small></div>
      <p>${intro}</p><div class="foot"><span class="metric"></span><a href="${directory}baugruppe.step" download>Baugruppe ↓</a></div></div>`;
    $('.cards').append(card);
    item.card=card;
    $('#stability').insertAdjacentHTML('beforeend',`<tr><td>${id} · ${name}</td><td>${cg} mm</td>${angles.map((a,i)=>`<td class="${a<12?'warn':''}" data-lage="${['Liegend','Rücken','Front'][i]}"><b>${one(a)}°</b><small>${one(margins[i])} mm</small></td>`).join('')}</tr>`);
    const links=[['gehaeuse.step','Schale + Boden · STEP'],['schale.stl','Schale · STL'],['boden.stl','Boden · STL'],['pruefung.json','Prüfwerte']];
    $('#notes').insertAdjacentHTML('beforeend',`<div class="paper"><h3>${id} · ${name}</h3><p>${note}</p><div class="sub" style="margin-top:10px">Zellen zum Pi-Stapel · ${one(data.cellGap)} mm</div><div class="files">${links.map(([file,title])=>`<a href="${directory+file}">${title}</a>`).join('')}</div></div>`);
    if(render && id===single) card.classList.add('chosen');
  }

  const T=window.THREE;
  const rad=Math.PI/180;
  const vector=(...v)=>new T.Vector3(...v);
  function paint(w,h,draw) {
    const canvas=document.createElement('canvas');
    canvas.width=w; canvas.height=h;
    draw(canvas.getContext('2d'));
    const tex=new T.CanvasTexture(canvas);
    tex.colorSpace=T.SRGBColorSpace;
    return tex;
  }

  function art(night) {
    return paint(960,540,c=>{
      const disc=(x,y,r,s)=>{c.fillStyle=s;c.beginPath();c.arc(x,y,r,0,Math.PI*2);c.fill()};
      const sky=c.createLinearGradient(0,0,0,540);
      sky.addColorStop(0,night?'#20234f':'#a0d4f1');
      sky.addColorStop(1,night?'#6c569d':'#fff2cd');
      c.fillStyle=sky;c.fillRect(0,0,960,540);
      if(night) {
        for(let i=0;i<42;i++) disc(20+(i*183.29)%930,20+(i*704.1)%303,1+(i*5.2)%4,'#ffecb9');
        disc(510,201,127,'#ffe19a');
        disc(565,155,112,'#343363');
        disc(425,202,7,'#48365f');
        c.strokeStyle='#48365f';c.lineWidth=7;c.beginPath();c.arc(451,236,16,0,Math.PI);c.stroke();
      } else {
        for(let i=0;i<12;i++){
          c.save();c.translate(485,225);c.rotate(Math.PI*i/6);c.fillStyle='#ffae3c';
          c.beginPath();c.roundRect(-10,-183,20,40,9);c.fill();c.restore();
        }
        disc(485,225,123,'#ffbf43');
        for(const x of [442,528]) {disc(x,210,10,'#4e3035');disc(x+(x-485)*.5,238,13,'#ff9569')}
        c.lineWidth=9;c.lineCap='round';c.strokeStyle='#543543';c.beginPath();c.arc(485,227,24,.12*Math.PI,.88*Math.PI);c.stroke();
        for(const [x,y] of [[115,135],[789,190]]) {
          for(const [dx,dy,r] of [[0,0,35],[47,-14,48],[99,0,31]]) disc(x+dx,y+dy,r,'#fff9e8');
          c.fillStyle='#fff9e8';c.fillRect(x,y,100,30);
        }
      }
      const hill=(color,d)=>{c.fillStyle=color;c.fill(new Path2D(d+' L960 550H0Z'))};
      hill(night?'#59558e':'#8fc9a4','M0 308Q130 210 361 333T960 270');
      hill(night?'#434576':'#509a88','M0 348Q170 420 385 355T960 385');
      hill(night?'#262952':'#25636c','M0 365Q190 285 430 405T960 354');
      c.fillStyle='#ffffffed';c.beginPath();c.roundRect(110,461,740,9,5);c.fill();
      c.fillStyle='#ffce6e';c.beginPath();c.roundRect(110,461,293,9,5);c.fill();disc(403,465,13,'#ffce6e');
    });
  }
  const sky=[art(false),art(true)];
  const shadow=paint(512,512,c=>{
    const f=c.createRadialGradient(256,256,1,256,256,256);
    for(const [x,a] of [[0,.55],[.54,.35],[.77,.13],[1,0]])f.addColorStop(x,'rgba(28,20,48,'+a+')');
    c.fillStyle=f;c.fillRect(0,0,512,512);
  });
  const unpack=(str,Type)=>new Type(Uint8Array.from(atob(str),ch=>ch.charCodeAt(0)).buffer);
  function viewer(item) {
    const {data,card,id}=item;
    const canvas=card.querySelector('canvas'),frame=canvas.parentElement;
    const renderer=new T.WebGLRenderer({canvas,antialias:true,alpha:true,preserveDrawingBuffer:true});
    renderer.setPixelRatio(2);
    renderer.localClippingEnabled=true;
    const scene=new T.Scene(),camera=new T.OrthographicCamera(-1,1,1,-1,.1,1800);
    camera.up.set(0,0,1);
    const root=new T.Group(),body=new T.Group();
    scene.add(root);root.add(body);
    const [w,d,h]=data.size;
    body.position.set(0,-d/2,-h/2);
    const [origin,normal]=data.section;
    const localPlane=new T.Plane().setFromNormalAndCoplanarPoint(vector(...normal),vector(...origin));
    const cp=new T.Plane();
    for(const [name,col,kind,p,f] of data.meshes){
      const geo=new T.BufferGeometry();
      geo.setAttribute('position',new T.BufferAttribute(Float32Array.from(unpack(p,Int16Array),x=>x/100),3));
      geo.setIndex(new T.BufferAttribute(unpack(f,Uint16Array),1));
      geo.computeVertexNormals();
      const cut=kind==='schnitt';
      // Innenflächen der Durchbrüche erhalten eine einfache Abschattung.
      const shade=name==='Schale'&&!cut;
      if(shade) {
        const xyz=geo.attributes.position, colors=[];
        for(let i=0;i<xyz.count;i++) {
          const x=Math.abs(xyz.getX(i)), y=xyz.getY(i), z=xyz.getZ(i);
          const grille=x<=66.1 && Math.abs(z-data.front+31.5)<18.1 && y<3.1;
          const flank=x>=w/2-3.1 && y>12 && y<d-12 && z>11 && z<data.front-5;
          const inner=grille?y:flank?w/2-x:0;
          const f=inner>.3 ? .11 : 1;
          colors.push(f,f,f);
        }
        geo.setAttribute('color',new T.Float32BufferAttribute(colors,3));
      }
      const mat=new T.MeshStandardMaterial({color:'#'+col,vertexColors:shade,roughness:.65,metalness:kind==='glas'?.13:0,
        side:cut?T.DoubleSide:T.FrontSide,polygonOffset:cut,polygonOffsetFactor:-1,polygonOffsetUnits:-1});
      const mesh=new T.Mesh(geo,mat);
      mesh.userData={kind,name};body.add(mesh);
    }
    const display=new T.Mesh(new T.PlaneGeometry(110.4,62.1),new T.MeshBasicMaterial({map:sky[0]}));
    display.position.set(data.glass,51.75*Math.cos(15*rad)+.85*Math.sin(15*rad),data.front+51.75*Math.sin(15*rad)-.85*Math.cos(15*rad));
    display.rotation.x=15*rad;body.add(display);
    // Dunkles Akustikvlies und die Spielgrafik sind reine Darstellungshilfen.
    const cloth=new T.Mesh(new T.PlaneGeometry(136,39),new T.MeshBasicMaterial({color:0x302d38}));
    cloth.rotation.x=Math.PI/2;cloth.position.set(0,3.04,data.front-31.5);body.add(cloth);
    const ground=new T.Mesh(new T.PlaneGeometry(1,1),new T.MeshBasicMaterial({map:shadow,transparent:true,opacity:.75,depthWrite:false,side:T.DoubleSide}));
    scene.add(ground);
    scene.add(new T.HemisphereLight(0xfffcfa,0xd4cddf,1.34));
    for(const [x,y,z,power,color] of [[-2,-4,6,2.14,0xfffcf8],[3,2,4,1.2,0xf6faff],[-4,3,1,.36,0xe8edff]]){
      const lamp=new T.DirectionalLight(color,power);lamp.position.set(x,y,z);scene.add(lamp)
    }
    let yaw,pitch,zoom,mode,dirty=false;
    const center=vector(0,0,0);
    function draw(){
      dirty=false;
      const W=frame.clientWidth,H=frame.clientHeight;
      if(W<1||H<1)return;
      if(canvas.width!==Math.floor(W*renderer.getPixelRatio())||canvas.height!==Math.floor(H*renderer.getPixelRatio()))renderer.setSize(W,H,false);
      const full=render||card.classList.contains('chosen');
      const extent=full?Math.max((render?272:mode===3?202:238)/W,(render?226:204)/H):Math.max(268/W,214/H);
      const dx=W*extent/(2*zoom),dy=H*extent/(2*zoom);
      Object.assign(camera,{left:-dx,right:dx,bottom:-dy,top:dy});camera.updateProjectionMatrix();
      camera.position.set(640*Math.cos(pitch)*Math.sin(yaw),-640*Math.cos(pitch)*Math.cos(yaw),640*Math.sin(pitch)).add(center);
      camera.lookAt(center);ground.visible=pitch>0&&mode!==3;
      renderer.render(scene,camera);
    }
    function redraw(){if(!dirty){dirty=true;requestAnimationFrame(draw)}}
    function pose(i){
      mode=i;zoom=1;
      yaw=[-30,27,-26,({A:-8,B:-81,S:82})[id]][i]*rad;
      pitch=[30,19,12,9][i]*rad;
      const cut=i===3;
      root.rotation.set(i===1?-Math.PI/2:i===2?Math.PI/2:0,0,i===1?Math.PI:0,'ZYX');
      body.updateWorldMatrix(true,true);
      cp.copy(localPlane).applyMatrix4(body.matrixWorld);
      for(const obj of body.children){
        const section=obj.userData.kind==='schnitt';
        obj.visible=!section||cut;
        obj.material.clippingPlanes=cut&&!section?[cp]:[];
      }
      display.material.map=sky[i===1?1:0];
      display.rotation.z=i===1?Math.PI:0;
      center.set(0,0,i===0?-2:i===3?0:-4);
      ground.position.set(0,0,-(i===0?h:d)/2-1.6);
      ground.scale.set(w*1.52,(i===0?d:i===1?h:data.front)*1.65,1);
      redraw()
    }
    let last;
    canvas.onpointerdown=e=>{
      last=[e.clientX,e.clientY];canvas.setPointerCapture(e.pointerId)
    };
    canvas.onpointermove=e=>{
      if(!canvas.hasPointerCapture(e.pointerId)||!last)return;
      yaw-=(e.clientX-last[0])*.009;
      pitch=Math.max(-1.5,Math.min(1.5,pitch+(e.clientY-last[1])*.009));
      last=[e.clientX,e.clientY];redraw();
    };
    canvas.onkeydown=e=>{
      if(e.key==='ArrowRight')yaw+=.14;
      else if(e.key==='ArrowLeft')yaw-=.14;
      else if(e.key==='ArrowUp')pitch=Math.min(1.5,pitch+.14);
      else if(e.key==='ArrowDown')pitch=Math.max(-1.5,pitch-.14);
      else if(e.key==='+')zoom=Math.min(2.6,zoom*1.12);
      else if(e.key==='-')zoom=Math.max(.6,zoom/1.12);
      else if(e.key==='Enter'||e.key==='Home')pose(mode);
      else return;
      e.preventDefault();redraw();
    };
    card.querySelector('.reset').onclick=()=>pose(mode);
    card.querySelector('.zoom-in').onclick=()=>{zoom=Math.min(2.6,zoom*1.15);redraw()};
    card.querySelector('.zoom-out').onclick=()=>{zoom=Math.max(.6,zoom/1.15);redraw()};
    const toggle=card.querySelector('.expand');
    toggle.onclick=()=>{
      const active=card.classList.toggle('chosen');
      document.body.classList.toggle('focus',active);
      toggle.innerHTML=active?icon('M6 6l12 12M6 18 18 6'):expand;
      zoom=1;
      toggle.title=active?'Schließen':'Vergrößern';
      toggle.setAttribute('aria-label',active?'Großansicht schließen':'Modell '+id+' vergrößern');
      redraw()
    };
    new ResizeObserver(redraw).observe(frame);
    return pose;
  }
  for(const i of items){
    if(render && i.id!==single)continue;
    try{i.pose=viewer(i)}
    catch(err){i.card.querySelector('.canvas').innerHTML='<div class="paper">Für die interaktive Ansicht bitte WebGL aktivieren. Die STEP-Datei lässt sich auch im CAD-Programm öffnen.</div>';console.error(err)}
  }
  const buttons=document.querySelectorAll('[data-pose]');
  function select(index){
    buttons.forEach((b,i)=>b.setAttribute('aria-pressed',String(i===index)));
    for(const i of items){
      i.pose?.(index);
      i.card.querySelector('.metric').innerHTML=index===3?i.cut:`Kippwinkel <b>${one(i.angles[index])}°</b>`;
    }
    $('#caption').textContent=captions[index];
  }
  buttons.forEach((button,index)=>button.onclick=()=>select(index));
  document.addEventListener('keydown',e=>{if(e.key==='Escape')$('.focus .chosen .expand')?.click()});
  select(Math.max(0,poses.indexOf(params.get('lage'))));
})();
