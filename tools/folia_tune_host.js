// esbuild entry point, resolved in the pinned visualizer/tune directory.
import {createRuntime} from './runtime';
import {buildTimedWords} from '../../../utils/lyrics/estimatedLineTiming';
import {DEFAULT_THEME, DAYLIGHT_THEME} from '../../../services/baseThemes';

const lines=FIXTURE.lines.map((l,i)=>{
  const startTime=l.t/1000,endTime=startTime+l.d/1000;
  const words=l.w?.length?l.w.map(w=>({text:w.x,startTime:w.t/1000,endTime:w.t/1000+w.d/1000})):buildTimedWords(l.x,startTime,endTime);
  return {startTime,endTime,fullText:l.x,words,translation:l.tr,id:i,isChorus:false};
});
function encode(bytes){
  let s='';
  for(let i=0;i<bytes.length;i+=8192)s+=String.fromCharCode(...bytes.subarray(i,i+8192));
  return btoa(s);
}
async function render(width,height,c,player){
  const host=document.createElement('div');
  host.style.cssText='width:'+width+'px;height:'+height+'px';
  document.body.appendChild(host);
  let now=0;
  const level={get:()=>Math.fround(Math.fround(Math.sin(Math.fround(Math.fround(now)*9)))*85+100)};
  const props={seed:'tune',paused:false,staticMode:false,reserveTop:0,character:c.character,scene:c.scene,
    keywordColors:true,showText:true,lyricsFontScale:1,transparent:false,theme:c.name==='day'?DAYLIGHT_THEME:DEFAULT_THEME,
    currentLineIndex:-1,currentTime:{get:()=>now},audioPower:level,audioBands:{bass:level,spectrum:{get:()=>[1]}}};
  const runtime=await createRuntime(host,{seed:props.seed,lines},new AbortController().signal,()=>props);
  const app=window.testApp;
  app.stop();
  const advance=(t,delta=t-now)=>{
    now=t;
    props.currentLineIndex=lines.findLastIndex(l=>l.startTime<=now);
    app.ticker.deltaMS=delta*1000;
    window.testTick();
  };
  // The two runs use identical audio and playhead samples. Only the ticker
  // delta changes: Frame.seconds differences vs. the renderer's f32 dt.
  const seconds=t=>{
    const ms=Math.round(t*1000)/1000;
    return Math.fround(ms)===t?ms:t;
  };
  let previous=0, clock=0;
  const sample=t=>{
    if (!player) return advance(seconds(t));
    const dt=Math.fround(Math.min(.05,Math.max(0,t-previous)));
    previous=t;
    clock=Math.min(40,Math.fround(clock+dt));
    advance(seconds(clock),dt);
  };
  if (c.at>40) throw Error('Tune fixture ends at 40 seconds');
  for(let i=0;i<c.at*60;i++){
    const t=Math.fround(i/60);
    if(t<Math.fround(c.at)) sample(t);
  }
  sample(Math.fround(c.at));
  app.render();
  const s=window.actor, g=window.grid;
  const row={name:(player?'tune-player-':'tune-')+width+'x'+height+'-'+c.name,scene:s.scene,act:s.act,t:s.t,cam:s.cam,x:s.x,y:s.y,walk:window.walk,
    pose:s.pose,trick:s.trick?.id??null,cols:g.cols,rows:g.rows,speed:window.plan.speed,lanes:window.plan.lanes,
    atlas:!player&&c.name==='first'?encode(window.ascii.getImageData(0,0,1536,24).data.filter((_,i)=>i%4===3)):null,
    grid:encode(g.data),actor:encode(window.sheet.getImageData(0,0,48,48).data),png:app.canvas.toDataURL()};
  runtime.destroy();
  host.remove();
  return row;
}
// Force poses independently of random selection, without changing the runtime.
import {Grid} from './grid';
import {stage} from './stage';
import {REST} from './mood';
import {TRICK_IDS} from './pet';
import {perform} from './tricks';
import {paintActor} from './actor';
import {decorate} from './decorations';
import {drawEffects} from './effects';
function actionChecks(){
  const hash=bytes=>{
    let h=2166136261;
    for(const n of bytes) h=Math.imul(h^n,16777619);
    return h>>>0;
  };
  const canvas=document.createElement('canvas');
  canvas.width=canvas.height=48;
  const ctx=canvas.getContext('2d',{willReadFrequently:true}), rows=[];
  const actors=['original','chatgpt','claude','deepseek','gemini','folia','kimi','glm'];
  for(const character of actors) for(const id of TRICK_IDS) for(const age of [.1,.55,1.05,1.73,2.82,4.85]){
    const trick={id,age,clock:age,length:5,keyword:false,variant:.73};
    const pose=perform(REST,trick,true);
    const g=new Grid(120,60);
    const s=stage(g,1,26.125,26.125,pose,trick);
    decorate(g,s,character);
    drawEffects(g,s,character,2.15);
    const anchor=paintActor(ctx,s,2.15,character);
    rows.push([character,id,age,anchor,hash(g.data),hash(ctx.getImageData(0,0,48,48).data)]);
  }
  return rows;
}
async function start(){
  if(PIXI.VERSION!=='8.21.0')throw Error('Use the version in the Folia lockfile');
  const rows=[];
  for(const player of [false,true]) for(const [w,h] of [[896,512],[512,896]])
    for(const c of CASES) rows.push(await render(w,h,c,player));
  rows[0].probes=actionChecks();
  const pre=document.createElement('pre');
  pre.textContent=JSON.stringify(rows);
  document.body.replaceChildren(pre);
}
start().catch(e=>{document.body.textContent='FAIL '+String(e)+' '+e.stack});
