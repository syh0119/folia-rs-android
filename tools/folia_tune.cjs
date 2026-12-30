// Run Folia's original Tune runtime and shaders inside an isolated WebGL2 page.
// node folia_tune.cjs CHECKOUT FIXTURE OUTPUT MODULES PIXI_DIST [CHROME_EXE]
const fs = require('node:fs');
const path = require('node:path');
const {pathToFileURL} = require('node:url');
const {execFileSync} = require('node:child_process');
const [src, fixture, out, modules, pixi, chrome] = process.argv.slice(2).map(p => path.resolve(p));
const folder = path.join(src,'src/components/visualizer/tune');
const esbuild = require(path.join(modules,'esbuild'));
const song = JSON.parse(fs.readFileSync(fixture, 'utf8'));
const cases = require('./folia_tune_cases.json');
const hooks = {
  'runtime.ts': [
    ['app.ticker.add(tick);', 'window.testApp = app; window.testTick = tick;'],
    ['view?.draw(actor, felt.beat, colors, props.transparent, props.character);',
     'window.grid = grid; window.walk = walk; window.actor = actor; window.plan = plan;'],
  ],
  'display.ts': [
    ['texture.source.update();', 'window.sheet = ctx; window.ascii = atlas;'],
  ],
};
async function run() {
  fs.mkdirSync(out,{recursive:true});
  const bundle = await esbuild.build({
    stdin:{contents:fs.readFileSync(path.join(__dirname,'folia_tune_host.js'),'utf8'), resolveDir:folder, loader:'js'},
    bundle:true, write:false, platform:'browser', nodePaths:[modules],
    define:{'import.meta.env.DEV':'false','import.meta.env.PROD':'true',
      FIXTURE:JSON.stringify(song), CASES:JSON.stringify(cases)},
    loader:{'.woff2':'empty','.fpx':'dataurl'},
    plugins:[{name:'tune-host',setup(b){
      b.onResolve({filter:/^pixi\.js$|\/beatFx(Live|Effects)$|^\.\/tuning$/},({path})=>({path,namespace:'host'}));
      b.onLoad({filter:/.*/,namespace:'host'},({path})=>({contents:
        path==='pixi.js'?'module.exports=window.PIXI;':
        path==='./tuning'?"export const scenes=['flight','hills','room','snow'];":
        path.endsWith('beatEffects')?'export const BEAT_EFFECT_IDS={};':
        'export const isBeatFxReady=()=>false,isBeatEffectPlaying=()=>false,getBeatFxEvents=()=>null,getBeatFxHeard=()=>({}),getBeatEffectStrength=()=>1;'}));
      // Observe the scene and actor after paint. Original TS files on disk stay intact.
      b.onLoad({filter:/[\\/]tune[\\/](runtime|display)\.ts$/},args=>{
        let contents=fs.readFileSync(args.path,'utf8');
        for(const [anchor,probe] of hooks[path.basename(args.path)]){
          if(!contents.includes(anchor)) throw Error('Probe anchor missing: '+anchor);
          contents=contents.replace(anchor,anchor+'\n'+probe);
        }
        return {contents,loader:'ts'};
      });
    }}],
  });
  const page = path.join(out,'tune-reference.html');
  const escape = code=>code.replace(/<\/script/gi,'<\\/script');
  fs.writeFileSync(page,'<!doctype html><meta charset=utf-8><meta http-equiv="Content-Security-Policy" content="default-src \'none\'; script-src \'unsafe-inline\' \'unsafe-eval\'; connect-src data:; img-src data:; style-src \'unsafe-inline\'"><body>'+
    '<script>window.onerror=(m,s,l,c,e)=>document.body.textContent="FAIL "+(e?.stack||m);</script>'+
    '<script>'+escape(fs.readFileSync(pixi,'utf8'))+'</script><script>'+escape(bundle.outputFiles[0].text)+'</script>');
  const html = execFileSync(chrome || 'C:/Program Files/Google/Chrome/Application/chrome.exe',
    ['--headless','--no-first-run','--no-default-browser-check','--disable-background-networking',
     '--user-data-dir='+path.join(out,'tune-chrome'),'--virtual-time-budget=180000','--dump-dom',pathToFileURL(page).href],
    {windowsHide:true, encoding:'utf8', timeout:210000, maxBuffer:48*1024*1024});
  const match=html.match(/<pre>(\[.*?\])<\/pre>/s);
  if(!match) throw Error(html.slice(-1500));
  const rows=JSON.parse(match[1]);
  const expected=new Set(['tune-','tune-player-'].flatMap(prefix=>
    ['896x512','512x896'].flatMap(size=>cases.map(c=>prefix+size+'-'+c.name))));
  for(const {name,png,grid,actor,atlas,probes,...stats} of rows){
    if(!/^data:image\/png;base64,/.test(png)||!/^tune-(player-)?(896x512|512x896)-[a-z]+$/.test(name)||!expected.delete(name))throw Error('bad WebGL output');
    const stem=path.join(out,name);
    if(probes) fs.writeFileSync(path.join(out,'tune.ref.actions.json'),JSON.stringify(probes));
    if(atlas) fs.writeFileSync(path.join(out,'tune.ref.atlas'),Buffer.from(atlas,'base64'));
    fs.writeFileSync(stem+'.png',Buffer.from(png.split(',')[1],'base64'));
    fs.writeFileSync(stem+'.ref.grid',Buffer.from(grid,'base64'));
    fs.writeFileSync(stem+'.ref.actor',Buffer.from(actor,'base64'));
    fs.writeFileSync(stem+'.ref.json',JSON.stringify(stats));
    console.log(JSON.stringify({name,...stats}));
  }
  if(expected.size) throw Error('missing: '+Array.from(expected));
}
run().catch(e=>{console.error(e);process.exitCode=1;});
