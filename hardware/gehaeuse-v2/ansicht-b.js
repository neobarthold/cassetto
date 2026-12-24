/* Cassetto B · Anzeigen der eingebetteten, aus b_druck.py erzeugten CAD-Netze. */
(() => {
  'use strict';
  const $ = sel => document.querySelector(sel);
  const params=new URLSearchParams(location.search);
  const render=params.has('bild');
  const poses=['liegend','ruecken','unten','explosion','detail','schnitt'];
  const captions=[
    ['Am Tag','Eine Schale ohne Fugen. Der Bildschirm liegt auf einer 15°-Schräge, der Lichtsockel sitzt hinten und beleuchtet die Wand.'],
    ['Am Bett','Zum Kind zeigen nur Display und glatte Flächen. Das Bild ist um 180° gedreht, der Deckel zeigt nach hinten. Das Gerät steht auf dem Lichtsockel, sein Schein fällt auf den Tisch.'],
    ['Unterseite','Ein Deckel, vier Schrauben. Der Schieber zwischen 0 und I schaltet das Gerät mit einem Stift aus und ein. Den Regler nach rechts ziehen, um den Deckel abzunehmen.'],
    ['Auf den Kopf gestellt','Alles kommt durch die Bodenöffnung. Display und Rahmen zuerst, dann Pi, Akku im Schlitten und Deckel. Der Lichtsockel kommt von hinten an die Schale.'],
    ['Anschluss von unten','Zwei Goldkontakte in der 45°-Fase. Den Regler nach links ziehen, um das Gegenstück einzusetzen.'],
    ['Blick von links','Der Schnitt liegt 1 mm rechts der Mitte. Gelb sind die Zellen, Blau ist die Platine der D.']
  ];
  if(render) document.body.classList.add('render');
  const slider=$('#abstand');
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

  function viewer(){
    const data=window.cassettoDruck,card=$('.stage');
    const canvas=card.querySelector('canvas'),frame=canvas.parentElement;
    const renderer=new T.WebGLRenderer({canvas,antialias:true,alpha:true,preserveDrawingBuffer:true});
    renderer.setPixelRatio(render?2:Math.min(2,window.devicePixelRatio||1.5));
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
      const shade=name==='01-schale'&&!cut;
      if(shade) {
        const xyz=geo.attributes.position, colors=[];
        for(let i=0;i<xyz.count;i++) {
          const x=Math.abs(xyz.getX(i)), y=xyz.getY(i), z=xyz.getZ(i);
          const grille=x<=66.1 && Math.abs(z-data.front+32.1)<18.1 && y<3.7;
          const inner=grille?y:0;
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
    display.position.set(0,51.75*Math.cos(15*rad)+(data.glass-.05)*Math.sin(15*rad),data.front+51.75*Math.sin(15*rad)-(data.glass-.05)*Math.cos(15*rad));
    display.rotation.x=15*rad;display.userData.kind='glas';body.add(display);
    // Dunkles Akustikvlies und die Spielgrafik sind reine Darstellungshilfen.
    const cloth=new T.Mesh(new T.PlaneGeometry(136,39),new T.MeshBasicMaterial({color:0x302d38}));
    cloth.rotation.x=Math.PI/2;cloth.position.set(0,3.04,data.front-32.1);cloth.userData.kind='tuch';body.add(cloth);
    const ground=new T.Mesh(new T.PlaneGeometry(1,1),new T.MeshBasicMaterial({map:shadow,transparent:true,opacity:.75,depthWrite:false,side:T.DoubleSide}));
    scene.add(ground);
    scene.add(new T.HemisphereLight(0xfffcfa,0xd4cddf,1.34));
    for(const [x,y,z,power,color] of [[-2,-4,6,2.14,0xfffcf8],[3,2,4,1.2,0xf6faff],[-4,3,1,.36,0xe8edff]]){
      const lamp=new T.DirectionalLight(color,power);lamp.position.set(x,y,z);scene.add(lamp)
    }
    const below=new T.DirectionalLight(0xfffcf8,1.5);below.position.set(-1.5,-2,-5);scene.add(below);

    let yaw,pitch,zoom,mode,dirty=false;
    const center=vector(0,0,0);
    // Körperkoordinaten, minus Z zeigt aus der Bodenöffnung heraus.
    const offsets={
      glas:[0,14,-92],rahmen:[0,22,-122],pi:[0,36,-164],
      schlitten:[0,128,-96],ups:[0,100,-96],zelle:[0,100,-96],
      deckel:[0,10,-214],schalter:[0,10,-196],deckelschraube:[0,10,-230],padboden:[0,10,-214],
      tonlinks:[-6,-52,-84],tonrechts:[6,-52,-84],
      sockel:[0,66,0],led:[0,96,0],scheibe:[0,120,0],sockelschraube:[0,146,0],
      sensor:[-78,-6,-60],schutz:[92,-10,-86],leitung:[0,0,0],
      riegel:[74,-16,-28],kontakt:[74,8,-52],fassung:[74,30,-74],stecker:[74,60,-104],pads:[0,160,0]
    };
    for(const obj of body.children)obj.userData.rest=obj.position.clone();
    function arrange(){
      const k=+slider.value/100;
      for(const obj of body.children){
        const {kind,rest}=obj.userData;
        obj.position.copy(rest);
        if(mode===3 && offsets[kind])obj.position.addScaledVector(vector(...offsets[kind]),k);
        if(mode===2 && ['deckel','schalter','deckelschraube','padboden'].includes(kind))obj.position.z-=k*(kind==='deckelschraube'?88:62);
        if(mode===4 && ['stecker','kabel'].includes(kind))obj.position.addScaledVector(vector(-38,22,-22),k);
      }
      redraw();
    }
    function draw(){
      dirty=false;
      const W=frame.clientWidth,H=frame.clientHeight;
      if(W<1||H<1)return;
      if(canvas.width!==Math.floor(W*renderer.getPixelRatio())||canvas.height!==Math.floor(H*renderer.getPixelRatio()))renderer.setSize(W,H,false);
      const wh=[[282,215],[260,218],[238,205],[400,452],[108,78],[230,137]][mode];
      const extent=Math.max(wh[0]/W,wh[1]/H);
      const dx=W*extent/(2*zoom),dy=H*extent/(2*zoom);
      Object.assign(camera,{left:-dx,right:dx,bottom:-dy,top:dy});camera.updateProjectionMatrix();
      camera.position.set(640*Math.cos(pitch)*Math.sin(yaw),-640*Math.cos(pitch)*Math.cos(yaw),640*Math.sin(pitch)).add(center);

      camera.lookAt(center);ground.visible=pitch>0&&mode<2;
      renderer.render(scene,camera);
      document.body.dataset.ready=poses[mode];
    }
    function redraw(){if(!dirty){dirty=true;requestAnimationFrame(draw)}}
    function pose(i){
      mode=i;zoom=1;
      yaw=[33,-29,-28,-34,174,-82][i]*rad;
      pitch=[30,18,-48,27,-31,7][i]*rad;
      const cut=i===5;
      below.visible=i===2;
      root.rotation.set(i===1?-Math.PI/2:i===3?Math.PI:0,0,i===1?Math.PI:0,'ZYX');
      body.updateWorldMatrix(true,true);
      cp.copy(localPlane).applyMatrix4(body.matrixWorld);
      for(const obj of body.children){
        const kind=obj.userData.kind,section=kind==='schnitt';
        obj.visible=(!section||cut) && (kind!=='kabel2'||i===1) &&
          (kind!=='kabel'||i===0||i===4) && (kind!=='tuch'||i<3) &&
          (kind!=='leitung'||i!==3) && (kind!=='stecker'||i!==2);
        obj.material.clippingPlanes=cut&&!section?[cp]:[];
      }
      display.material.map=sky[i===1?1:0];
      display.rotation.z=i===1?Math.PI:0;
      center.set(0,0,-2);
      if(i===1)center.set(0,0,-7);
      if(i===2)center.set(0,0,-16);
      if(i===4)center.copy(vector(...data.socket)).add(body.position).add(vector(-14,15,-11));
      if(i===3)center.set(6,-70,88);
      ground.position.set(0,0,-(i===0?h:d+2*data.base)/2-1.92);
      ground.scale.set(w*1.52,(i===0?d:h)*1.65,1);
      arrange();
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

    slider.oninput=arrange;
    new ResizeObserver(redraw).observe(frame);
    return pose;
  }
  let show;
  try { show=viewer() } catch(error) {
    $('.canvas').hidden=true;
    $('.tools').hidden=true;
    $('#ersatz').hidden=false;
    show=i=>{
      $('#ersatz img').src=(window.cassettoBilder||[])[i]||'';
      $('#abzug').hidden=true;
    };
    console.warn('Statische CAD-Bilder',error);
  }
  const buttons=document.querySelectorAll('[data-pose]');
  function select(index){
    buttons.forEach((b,i)=>b.setAttribute('aria-pressed',String(i===index)));
    $('#ansicht').textContent=captions[index][0];
    $('#beschreibung').textContent=captions[index][1];
    $('#abzug').hidden=index<2||index>4;
    $('#regler').textContent=['','','Deckel abnehmen','Teile trennen','Stecker abziehen',''][index];
    slider.value=[0,0,0,100,76,0][index];
    show(index);
  }
  buttons.forEach((b,i)=>b.onclick=()=>select(i));
  for (const a of document.querySelectorAll('[data-show]'))a.onclick=()=>select(poses.indexOf(a.dataset.show));
  select(Math.max(0,poses.indexOf(params.get('bild'))));
})();
