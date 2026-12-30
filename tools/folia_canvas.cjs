// Exercise upstream TypeScript drawing functions with the host test fixture.
// node folia_canvas.cjs CHECKOUT FIXTURE OUTPUT MODULES STYLE
const fs = require('node:fs'), path = require('node:path');
const [src,fixture,dest,modules,style] = process.argv.slice(2).map((s,i)=>i===4?s:path.resolve(s));
const esbuild = require(path.join(modules,'esbuild'));
const {createCanvas} = require(path.join(modules,'@napi-rs/canvas'));
global.OffscreenCanvas = class { constructor(w,h){return createCanvas(w,h)} };
global.document={createElement:t=>createCanvas(1,1), fonts:{check:()=>true}};
// Skia's CSS parser reads a leading non-hundred weight as a size. Select the nearest static face.
const proto=Object.getPrototypeOf(createCanvas(2,2).getContext('2d'));
const font=Object.getOwnPropertyDescriptor(proto,'font');
Object.defineProperty(proto,'font',{...font,set(s){font.set.call(this,s.replace(/^(\d+) (?=[.\d]+px)/,(_,w)=>Math.round(+w/100)*100+' '))}});
if(process.env.FOLIA_MEASURE){
 const proto=Object.getPrototypeOf(createCanvas(2,2).getContext('2d')),measure=proto.measureText;
 let n=0;
 proto.measureText=function(text){ const t=measure.call(this,text); if(n++<8)console.log(this.font,text,t.width);return t };
}
const folder=path.join(src,'src/components/visualizer',style);
const refs={
 pendolo:['pendoloClockworkDraw2d', 'pendoloClockworkMotion', 'pendoloMotionProfile', 'pendoloGeometry', 'pendoloTimeline', 'pendoloTextLayout', '../../../utils/lyrics/graphemeTiming'],
 fume:['fumeArticleLayout','fumeBlockFrame','fumeCanvasText','fumeCamera','fumeCameraStep','FumeBackground'],
 miro:['miroPaper','miroTiming','tuning','../../scenes/engine/lyricPhase'],
};
// Run VisualizerMiro's own layout and draw effect once per canvas. An empty stroke
// source exercises the component's opacity * progress fallback for every glyph.
const miroRef={current:null};
const miroHost={
 react:{useMemo:f=>f(),useRef:()=>miroRef,useEffect:f=>f()?.()},
 'react/jsx-runtime':{jsx:()=>null,jsxs:()=>null},
 '../fontStrokes/useStrokeWriteSource':{useStrokeWriteSource:()=>({decisions:new Map(),getStrokes:()=>null})},
 '../renderQuality/useLyricRenderQuality':{useLyricRenderQuality:()=>({scale:1})},
 '../VisualizerShell':{},'./MiroSnowNight':{},
};
let entry=[...refs[style],'../../../utils/lyrics/estimatedLineTiming','../../../services/baseThemes'].map(x=>'export * from "./'+x+'";').join('\n');
if(style==='miro'){
 entry+='\nexport {default as VisualizerMiro} from "./VisualizerMiro";';
 global.window={devicePixelRatio:1};
 global.ResizeObserver=class {observe(){} disconnect(){}};
 Object.assign(document.fonts,{addEventListener(){},removeEventListener(){}});
}
const hostOptions=style==='miro'?{absWorkingDir:folder,external:Object.keys(miroHost)}:{};
const result=esbuild.buildSync({...hostOptions,stdin:{contents:entry,resolveDir:folder,loader:'ts'},nodePaths:[modules],bundle:true,platform:'node',format:'cjs',write:false,define:{'import.meta.env.DEV':'false','import.meta.env.PROD':'true'},loader:{'.woff2':'empty','.fpx':'binary'}});
const api={exports:{}};
const load=style==='miro'?id=>miroHost[id]??require(id):require;
new Function('module','exports','require',result.outputFiles[0].text)(api,api.exports,load);
const mod=api.exports;
const song=JSON.parse(fs.readFileSync(fixture));
function parse(w){
 const startTime=w.t/1000;
 return {text:w.x,startTime,endTime:startTime+(w.durationMs??w.d)/1000};
}
const lines=song.lines.map((l,i)=>{
 const {startTime,endTime}=parse(l);
 const words=l.w?.length?l.w.map(w=>({...parse(w),syllables:w.syllables?.map(s=>s.text!=null?s:parse(s))})):mod.buildTimedWords(l.x,startTime,endTime);
 return {startTime,endTime,fullText:l.x,words,translation:l.tr,id:i,isChorus:false,
  ...(style==='miro'&&!l.w?.length?{estimatedWordTiming:true}:{})};
});
function drawMiro({width,height},time,theme,ctx,translated){
 const power=Math.sin(time*9)*85+100;
 const {lineIndex,phase}=mod.computeLyricPhase(lines,time);
 const page=lineIndex<0?null:mod.miroPage(lines[lineIndex],lines[lineIndex+1]?.startTime??Infinity);
 const motion=page&&mod.miroPageMotion(page,time);
 miroRef.current=Object.assign(ctx.canvas,{clientWidth:width,clientHeight:height});
 mod.VisualizerMiro({
  lines,theme,tuning:mod.defaults,isDaylight:theme===mod.DAYLIGHT_THEME,
  currentTime:{get:()=>time,on:()=>{}},audioPower:{get:()=>power},audioPowerMax:255,
  songTitle:song.title,songArtist:song.artist,showSubtitleTranslation:translated,
 });
 miroRef.current=null;
 return {lineIndex,phase,translated,motion};
}
function drawFume(viewport,time,theme,ctx) {
 const gen=mod.buildArticleLayout(lines,viewport,theme,1,{heroScale:1});
 let value; do {value=gen.next()}while(!value.done);
 const article=value.value, state=mod.createFumeCameraState();
 mod.syncFumeCameraToArticle(state,article);
 const overviewCamera=mod.resolveArticleOverviewCamera(article,viewport);
 const background=mod.buildFumeBackgroundScene({viewport,world:article,paperBounds:article.paperBounds,seed:'fume:'+theme.name});
 const lineIndex=lines.findLastIndex(l=>l.startTime<=time);
 for(let frame=0;frame<240;frame++)mod.stepFumeCamera(state,{article,time:time+Math.min(0,frame-120)/120,now:time*1000,dt:1/60,lineIndex,viewport,overviewCamera,overviewStartTime:15.6,cameraSpeed:1,cameraTrackingMode:'smooth',staticMode:false,animationIntensity:'normal'});
 const c=state.camera;
 const {backgroundCenterX:originX,backgroundCenterY:originY,backgroundCameraX:cameraX,backgroundCameraY:cameraY,backgroundScale}=mod.resolveFumeBackgroundView(background,c,viewport);
 ctx.translate(viewport.width/2,viewport.height/2);
 ctx.save();ctx.scale(backgroundScale,backgroundScale);ctx.translate(-cameraX,-cameraY);
 const level=Math.sin(time*9)*85+100;
 mod.drawFumeBackground({context:ctx,scene:background,theme,time,audioLevels:{treble:140,vocal:level,mid:110,lowMid:level*0.8},parallax:{originX,originY,cameraX,cameraY,strength:0.72}});
 ctx.restore();ctx.scale(c.scale,c.scale);ctx.translate(-c.x,-c.y);
 for (const b of article.blocks) {
    const timing=mod.resolveFumeBlockTiming(b,time,lines[b.sourceLineIndex+1]?.startTime??null,1);
    if(!mod.isFumeBlockOnScreen(b,c,viewport))continue;
    mod.drawFumeLiveBlock(ctx,b,timing,{time,theme,glowIntensity:1,...mod.resolveFumeGlowBases('normal',1),showPrintStamp:true});
 }
 return {camera:[c.x,c.y,c.scale],blocks:article.blocks.map(b=>[b.sourceLineIndex,b.x,b.y,b.fontPx,b.lineHeight])};
}
function drawPendolo({width:w,height:h},t,theme,ctx) {
 const tuning={wheelCenterX:0,wheelCenterY:.5,arcRadius:.42,arcAngleDeg:100,activeScale:1.25};
 const last=lines.findLastIndex(l=>l.startTime<=t);
 const target=mod.resolvePendoloFallbackAnchorIndex(lines,last>=0&&t<=lines[last].endTime?last:-1,last,last>=0,t);
 const radius=.42*Math.min(w,h),offset=.06*Math.min(w,h),max=Math.max(140,Math.min(w*.46,w-radius-48));
 const state=mod.createPendoloClockworkMotionState(),profile=mod.resolvePendoloMotionProfile('normal');
 const bass=Math.sin(t*9)*85+100;
 let motion;
 for(let i=0;i<Math.round(t*60);i++)motion=mod.stepPendoloClockworkMotion(state,1/60,bass,false,profile);
 mod.drawPendoloClockwork2d(ctx,{...motion,centerX:0,centerY:h*.5,baseRadius:radius,lyricRingRadius:radius+offset,
  escapementAngle:target*(100*Math.PI/180/8),primaryTextColor:theme.primaryColor,accentTextColor:theme.accentColor,
  backgroundColor:theme.backgroundColor,showGearDecor:'subtle',showCenterGradient:true,showCover:false,coverImage:null});
 const font=px=>'400 '+px+'px "Microsoft YaHei"';
 ctx.save();ctx.translate(.2*radius,h*.5-.75*radius);
 ctx.strokeStyle=theme.accentColor;ctx.globalAlpha=.62;ctx.lineWidth=1.2;
 ctx.beginPath();
 for(let i=0;i<10;i++){const a=(i*.1-.25)*2*Math.PI,r=Math.max(14,.13*radius)*(i%2?.23:.45);ctx.lineTo(r*Math.cos(a),r*Math.sin(a))}
 ctx.closePath();ctx.stroke();ctx.restore();
 const heights=lines.map(l=>mod.buildPendoloTextLayout(l.fullText,font(28),max/1.25,34).height*1.25);
 const items=mod.calculatePendoloWheelLayout(lines,target,0,w,h,tuning,offset,heights);
 for(const it of items){
    const active=it.isActive,px=active?28:22,lh=active?34:33;
    const layout=mod.buildPendoloTextLayout(it.line.fullText,font(px),max/it.scale,lh);
    const times=mod.buildLineGraphemeTimeline(it.line);
    ctx.save();ctx.translate(it.x,it.y);ctx.rotate(it.angleRad*.35);ctx.scale(it.scale,it.scale);
    ctx.font=font(px);ctx.textBaseline='middle';ctx.fillStyle=theme.primaryColor;
    if(!active)ctx.letterSpacing=(.01*px)+'px';
    for(const [j,row] of layout.lines.entries()){
      const y=(j+.5)*lh-layout.height/2;
      ctx.globalAlpha=it.alpha*(active?.52:.75);ctx.fillText(row.text,0,y);
      if(!active||t<(times[row.graphemeStart]?.startTime??it.line.endTime))continue;
      let fill=0;
      for(const [k,unit] of mod.splitLyricGraphemes(row.text).entries()){
        const timing=times[k+row.graphemeStart];
        if(t<timing.startTime)break;
        fill+=ctx.measureText(unit).width*Math.min(1,(t-timing.startTime)/Math.max(.001,timing.endTime-timing.startTime));
        if(t<=timing.endTime)break;
      }
      const color=[1,3,5].map(i=>Math.round(parseInt(theme.primaryColor.slice(i,i+2),16)*.68+parseInt(theme.accentColor.slice(i,i+2),16)*.32));
      const soft=Math.min(16,Math.max(8,px*.42));
      const grad=ctx.createLinearGradient(fill-soft,0,fill+soft,0);
      for(const [off,a] of [[0,1],[.5,.84],[1,0]])grad.addColorStop(off,'rgba('+color+','+a+')');
      ctx.save();ctx.fillStyle=grad;ctx.globalAlpha=it.alpha;ctx.fillText(row.text,0,y);ctx.restore();
    }
    ctx.restore();
 }
 return {target,heights,items:items.map(i=>[i.index,i.angleDeg,i.scale])};
}
const render={pendolo:drawPendolo,fume:drawFume,miro:drawMiro}[style];
const frames=[['first',8.16],['next',11.7],['day',8.16],['end',18]];
if(style==='miro')frames.push(['translated',8.16]);
for(const [width,height] of [[896,512],[512,896]])for(const [suffix,t] of frames){
 const canvas=createCanvas(width,height),ctx=canvas.getContext('2d'),theme=suffix==='day'?mod.DAYLIGHT_THEME:mod.DEFAULT_THEME;
 ctx.fillStyle=theme.backgroundColor;ctx.fillRect(0,0,width,height);
 const out=render({width,height},t,theme,ctx,suffix==='translated');
 const file=path.join(dest,style+'-'+width+'x'+height+'-'+suffix);
 fs.writeFileSync(file+'.png',canvas.toBuffer('image/png'));
 fs.writeFileSync(file+'.json',JSON.stringify(out));
 if(suffix==='first')console.log(width,height,out);
}
