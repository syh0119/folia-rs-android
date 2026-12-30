// Offline WebGL reference for the pinned Folia checkout.
// node folia_diorama.cjs CHECKOUT FIXTURE OUTPUT MODULES [CHROME_EXE]
const fs = require('node:fs');
const path = require('node:path');
const {pathToFileURL} = require('node:url');
const {execFileSync} = require('node:child_process');
const [src, fixture, out, modules, chrome] = process.argv.slice(2).map(p => path.resolve(p));
const folder = path.join(src, 'src/components/visualizer/diorama');
const esbuild = require(path.join(modules, 'esbuild'));
fs.mkdirSync(out, {recursive:true});
const song = JSON.parse(fs.readFileSync(fixture, 'utf8'));

// Only the host is simulated. Keep the checkout's original components, camera,
// geometry, materials, shaders and text rasterizer inside the browser bundle.
async function run() {
  const built = await esbuild.build({
    stdin:{contents:fs.readFileSync(path.join(__dirname,'folia_diorama_host.js'),'utf8').split('// BUNDLE')[1],
      resolveDir:folder,loader:'js'}, bundle:true, write:false, platform:'browser',
    nodePaths:[modules], jsx:'transform', tsconfigRaw:{compilerOptions:{jsx:'react'}},
    define:{'import.meta.env.DEV':'false','import.meta.env.PROD':'true', FIXTURE:JSON.stringify(song)},
    plugins:[{name:'offline-host',setup(b) {
      b.onResolve({filter:/^(react|@react-three\/fiber)$|\/(beatFxLive|motionSignals)$/},
        ({path})=>({path,namespace:'host'}));
      b.onLoad({filter:/.*/,namespace:'host'},()=>({contents:
        'export default window.host; export const {useMemo,useRef,useState,useEffect,useFrame,useThree,beatImpact,downbeatImpact,'+
        'getBeatFxFiredCounts,isBeatFxReady,getBeatFxIntensities,getBeatFxLastBeat,getBeatFxLastDownbeat,getBeatFxTrackScale} = window.host;'}));
    }}], loader:{'.woff2':'empty','.fpx':'binary'}
  });
  const host = fs.readFileSync(path.join(__dirname,'folia_diorama_host.js'),'utf8').split('// BUNDLE')[0];
  const page = path.join(out, 'diorama-reference.html');
  const js = built.outputFiles[0].text.replace(/<\/script/gi, '<\\/script');
  fs.writeFileSync(page,'<!doctype html><meta charset=utf-8><meta http-equiv="Content-Security-Policy" content="default-src \'none\'; script-src \'unsafe-inline\'; img-src data:"><body><script>'+
    'window.onerror=(m,s,l,c,e)=>document.body.textContent="FAIL "+(e?.stack||m);'+host+'</script><script>'+js+'</script>');
  const html = execFileSync(chrome || 'C:/Program Files/Google/Chrome/Application/chrome.exe',
    ['--headless','--no-first-run','--no-default-browser-check','--disable-background-networking',
     '--user-data-dir='+path.join(out,'diorama-chrome'),'--dump-dom',pathToFileURL(page).href],
    {windowsHide:true, encoding:'utf8', timeout:120000, maxBuffer:32*1024*1024});
  const match = html.match(/<pre>(\[.*?\])<\/pre>/s);
  if (!match) throw Error(html.slice(-1500));
  const rows = JSON.parse(match[1]);
  if (rows.length !== 8) throw Error('incomplete reference');
  for (const row of rows) {
    const {png,...metrics} = row;
    if(!/^data:image\/png;base64,/.test(png)||!/^diorama-(896x512|512x896)-(first|day|next|end)$/.test(row.name))
      throw Error('bad WebGL output');
    fs.writeFileSync(path.join(out,row.name+'.png'),Buffer.from(png.split(',')[1],'base64'));
    console.log(JSON.stringify(metrics));
  }
}
run().catch(err=>{console.error(err); process.exitCode=1;});
