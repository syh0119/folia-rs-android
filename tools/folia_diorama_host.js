// Mount only the Three primitives used by DioramaScene. Preserve component refs across
// line changes, and flush the neighbour raster queue before capturing each frame.
window.host = (() => {
  let refs, index, state, frames, effects;
  const slots = new Map();
  const zero = {get:()=>0};
  const host = {
    reset(s) { slots.clear(); state=s; },
    begin() { frames=[]; effects=[]; },
    end() { for (const f of effects) f(); },
    tick(t,dt) { state.clock.elapsedTime=t; for (const f of frames) f(state,dt); },
    Fragment:Symbol('fragment'), useMemo:f=>f(), useThree:f=>f(state),
    useRef(initial) { return refs[index++] ??= {current:initial}; },
    useState:initial=>[initial,()=>{}],
    useEffect(f,deps) {
      const r = host.useRef();
      if (!r.current || deps.some((x,i)=>x!==r.current[i])) {
        effects.push(f); r.current=deps;
      }
    },
    useFrame(f) { frames.push(f); },
    createElement:(type,props,...children)=>({type,props:props||{},children}),
    beatImpact:zero, downbeatImpact:zero,
    isBeatFxReady:()=>false, getBeatFxFiredCounts:()=>({beats:0,downbeats:0}),
    mount(node,parent,T) {
      if (!node) return;
      if(Array.isArray(node)) { for(const child of node) host.mount(child,parent,T); return; }
      const {type,props,children}=node;
      if(typeof type==='function') {
        if(!slots.has(type)) slots.set(type,[]);
        refs=slots.get(type); index=0;
        host.mount(type(props),parent,T); return;
      }
      if(type===host.Fragment) return host.mount(children,parent,T);
      const {args=[],ref,key,attach,...params}=props;
      const Class=T[type[0].toUpperCase()+type.slice(1)];
      const obj=new Class(...args);
      if(obj.isMaterial) { obj.setValues(params); parent.material=obj; }
      else if(obj.isBufferGeometry) parent.geometry=obj;
      else if(obj.isBufferAttribute) parent.setAttribute(attach.split('-')[1],obj);
      else {
        for(const [k,v] of Object.entries(params)) {
          if(Array.isArray(v)) obj[k].fromArray(v);
          else if(v?.isQuaternion) obj[k].copy(v);
          else obj[k]=v;
        }
        parent.add(obj);
      }
      if(typeof ref==='function') ref(obj); else if(ref) ref.current=obj;
      host.mount(children,obj,T);
    }
  };
  window.requestAnimationFrame=f=>{f();return 1;};
  return host;
})();
// BUNDLE
import * as T from 'three';
import CameraRig from './CameraRig';
import DioramaScene from './DioramaScene';
import {appendSegment,createSequencerState} from './dioramaSequencer';
import {getDioramaShot,resolveDioramaMotionParams} from './cameraPath';
import {DEFAULT_DIORAMA_TUNING as defaults} from '../../../types';
import {DEFAULT_THEME,DAYLIGHT_THEME} from '../../../services/baseThemes';
import {buildTimedWords} from '../../../utils/lyrics/estimatedLineTiming';

const host=window.host;
const sequencer=createSequencerState(), seed='diorama';
const words=w=>({text:w.x,startTime:w.t/1000,endTime:w.t/1000+(w.durationMs??w.d)/1000});
const lines=FIXTURE.lines.map((l,id)=>{
  const {startTime,endTime}=words(l);
  return {id,startTime,endTime,fullText:l.x,isChorus:false,
    words:l.w?.length?l.w.map(words):buildTimedWords(l.x,startTime,endTime)};
});
appendSegment(sequencer,{seed,lines,round:0,placementOrigin:{x:0,y:0,z:0}});
const gl=new T.WebGLRenderer({alpha:true,antialias:true,preserveDrawingBuffer:true});
gl.toneMapping=T.ACESFilmicToneMapping;
gl.debug.onShaderError=(ctx,program,v,f)=>{throw Error(ctx.getProgramInfoLog(program)+ctx.getShaderInfoLog(v)+ctx.getShaderInfoLog(f));};
const frames=[];
for(const [w,h] of [[896,512],[512,896]]) for(const [suffix,end] of [['first',8.16],['next',11.7],['day',8.16],['end',18]]) {
  gl.setSize(w,h,false);
  const scene=new T.Scene(), camera=new T.PerspectiveCamera(55,w/h,0.1,1000);
  camera.position.set(0,0.6,9);
  const theme={...(suffix==='day'?DAYLIGHT_THEME:DEFAULT_THEME),fontFamily:'Microsoft YaHei',fontWeight:700};
  const motion=resolveDioramaMotionParams(defaults,theme.animationIntensity);
  const activeLineWidthRef={current:0};
  let now=0, idx=-1;
  const level=()=>Math.sin(now*9)*85+100;
  const props={...defaults,theme,sequencer,motion,activeLineWidthRef,transitionEpoch:0,transitionOutgoingIndex:null,
    currentTime:{get:()=>now},audioPower:{get:level},audioBands:{bass:{get:level},mid:{get:()=>110},
      lowMid:{get:()=>level()*0.8},treble:{get:()=>140}},showLyrics:true,lyricsFontScale:1,gradientIntensity:0};
  host.reset({gl,camera,scene,clock:{elapsedTime:0}});
  function tick(t,dt) {
    now=t;
    const current=Math.max(0,lines.findLastIndex(l=>l.startTime<=t));
    if(idx!==current) {
      idx=current;
      props.globalIndex=idx;
      for(let n=0;n<2;n++) {
        scene.clear(); host.begin();
        host.mount(host.createElement(CameraRig,props),scene,T);
        host.mount(host.createElement(DioramaScene,props),scene,T);
        host.end();
      }
    }
    host.tick(t,dt);
  }
  const last=Math.floor(end*60);
  for(let i=Math.max(0,last-360)+1;i<=last;i++) tick(i/60,1/60);
  if(end>last/60) tick(end,end-last/60);
  gl.render(scene,camera);
  if(gl.getContext().isContextLost() || gl.info.render.points===0 || gl.info.render.triangles===0) throw Error('WebGL render failed');
  const c=document.createElement('canvas'); c.width=w; c.height=h;
  const ctx=c.getContext('2d');
  ctx.fillStyle=theme.backgroundColor; ctx.fillRect(0,0,w,h); ctx.drawImage(gl.domElement,0,0);
  ctx.font='700 128px "Microsoft YaHei"'; ctx.textBaseline='middle';
  const baseline=-ctx.measureText(lines[idx].fullText).alphabeticBaseline/128;
  frames.push({name:'diorama-'+w+'x'+h+'-'+suffix,idx,baseline,shot:getDioramaShot(idx,lines,seed,motion.subMode),
    width:activeLineWidthRef.current,eye:camera.position.toArray(),q:camera.quaternion.toArray(),
    points:gl.info.render.points,triangles:gl.info.render.triangles,png:c.toDataURL()});
  scene.traverse(o=>{ o.geometry?.dispose(); o.material?.dispose(); });
}
gl.dispose();
const pre=document.createElement('pre');
pre.textContent=JSON.stringify(frames);
document.body.replaceChildren(pre);
