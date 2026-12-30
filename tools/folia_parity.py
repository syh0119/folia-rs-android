"""Extract plain-data Rust MCP oracles from an unmodified Folia 0.8.6 checkout."""
from pathlib import Path
import argparse
import json

REV = "dee99ca420944f16d0f54c6a318ccfe04f7654ce"


def part(source, begin, end=None):
    i = source.index(begin)
    return source[i:source.index(end, i) if end else None].replace('export const ', 'const ')


def fume(read):
    math = read("fumeMath.ts")
    reveal = read("fumeReveal.ts")
    camera = read("fumeCamera.ts")
    code = '\n'.join((
        part(math, "export const clamp", "export const mix"),
        part(math, "export const hashString"),
        part(reveal, "const resolveWordRevealProgress", "const hasRevealCompleted"),
        part(reveal, "export const resolveVisualProgress", "export const resolvePrintedGraphemeCount"),
        part(camera, "export const resolveCameraScaleForBlock", "export const resolveCameraRetargetDuration"),
        """
export function seed(text: string): number { return seeded(text); }
export function scale(height: number, width: number, line: number): number {
    return resolveCameraScaleForBlock({lineHeight: line}, {height, width});
}
export function visual(start: number, duration: number, time: number, cutoff: number): number {
    return resolveVisualProgressWithCutoff(start, duration, time, cutoff);
}
export function printed(start: number, end: number, length: number, time: number): number {
    return resolvePrintedGlyphsInRange({start:0, end:length, word:{startTime:start, endTime:end}}, time);
}
"""))
    inputs = [('seed', [x]) for x in ['浮名', 'e\u0301🎼', 'Midnight Default:4:1747.2:3:晚风', '👩‍💻']]
    inputs += [('scale', list(args)) for args in [(512,896,70),(896,512,20),(1800,1200,100)]]
    for ms in range(-10, 1210, 10):
        inputs.append(('printed', [1, 2, 7, 1+ms/1000]))
        inputs.append(('visual', [1, 1.1, 1+ms/1000, 1.9]))
    return code, inputs


def fumedetail(read):
    code = "\n".join((
        part(read("fumeMath.ts"),"export const clamp","export const mix"),
        part(read("fumeMath.ts"),"export const hashString"),
        part(read("fumeReveal.ts"), "const resolveWordRevealProgress", "const hasRevealCompleted"),
        """
export function seedUnits(units: number[]): number {
    return seeded(units.map(unit => String.fromCharCode(unit)).join(''));
}
export function timedPrinted(start: number, end: number, length: number, time: number, starts: number[]): number {
    return resolvePrintedGlyphsInRange({start:0, end:length, word:{startTime:start, endTime:end, syllables:starts},
        graphemeTimings:starts.map(startTime => ({startTime}))}, time);
}
"""))
    inputs = [('seedUnits',[x]) for x in [[55296],[57343],[65533],[55356,57276],[0,65537,-1]]]
    for starts in [[0,0.1,0.2,0.9],[0.5,0.2,0.9],[],[0.5]]:
        for t in [-0.01,0,0.1,0.2,0.9,0.999,1]:
            for n in [3,4,5]:
                inputs.append(('timedPrinted',[0,1,n,t,starts]))
    return code, inputs


def pendolo(read):
    code = '\n'.join((
        part(read('pendoloTimeline.ts'),'export const resolvePendoloFallbackAnchorIndex'),
        part(read('pendoloClockworkMotion.ts'), 'export const normalizePendoloBass', '/**'),
        part(read('pendoloClockworkScene.ts'),'export const resolvePendoloClockworkAnchors','/**'),
        """
export function opacity(base: number, rotation: number, value: number): number {
    return resolvePendoloRotatingLineOpacity(base, rotation, value);
}
export function bass(value: number): number { return normalizePendoloBass(value); }
export function axis(radius: number, lyric: number): number {
    return resolvePendoloClockworkAnchors({centerX:0,centerY:0,baseRadius:radius,lyricRingRadius:lyric}).focalAxisEndRadius;
}
export function anchor(count: number, active: number, last: number, seen: boolean, time: number, end: number): number {
    return resolvePendoloFallbackAnchorIndex({length:count, at:()=>count>0?{endTime:end}:undefined},active,last,seen,time);
}
"""))
    inputs = [('opacity',[a,r,.72]) for a in range(-116,117,2) for r in [-1,0,1]]
    inputs += [('anchor',[5,a,2,seen,t,17.5]) for a in [-1,0,2,4,5] for seen in [False,True] for t in [0,8.16,17.5,17.501]]
    inputs += [('axis',[n*.42,n*.48]) for n in (320,512,900,1440,4096)]
    inputs += [('bass',[x]) for x in [0,.1,1,1.01,10,255,256]]
    return code,inputs


def miro(read):
    source = read('miroTiming.ts')
    timing = read('../fontStrokes/strokeWriteTiming.ts')
    code = '\n'.join((
        part(source, 'export const miroPage =', 'export const miroPageMotion'),
        part(timing,'export const WRITE_MIN_SECONDS','const easeOutCubic'),
        """
export function page(start: number, end: number, next: number): number[] {
    const p = miroPage({startTime:start, endTime:end}, next);
    return [p.end,p.enter,p.exit,p.duration];
}
export function windowEnd(start: number, end: number): number {
    return resolveWriteWindowEnd(start,end);
}
export function writing(a: number,b: number,next: number,n: number,i: number,timed: boolean,s: number,e: number): number[] {
    const line = {startTime:a,endTime:b}, glyphs = {length:n}, g = {startTime:s,endTime:e};
""",
        part(source, '    const page = miroPage(line, next);','    const timed = hasWordTiming'),
        part(source, '    const overlap =','    // 匹配'),
        part(source,'        const startTime = timed','        return { ...g,'),
        '        return [startTime, duration];\n}'))
    inputs=[]
    for n in (1,3,12,38):
        for span in (0,.02,.15,.48,1,4.28,12.5):
            for offset in (-.12,0,.6,.60001,12):
                a,b=1,1+span
                inputs.append(('page',[a,b,b+offset]))
                for i in {0,n//2,n-1}:
                    for timed in (True,False):
                        inputs.append(('writing',[a,b,b+offset,n,i,timed,a+i*span/n,a+(i+1)*span/n]))
    inputs += [('windowEnd',[1,1+d]) for d in (-1,0,.2999,.3,.6,1,1.001,2)]
    return code,inputs


def diorama(read):
    source = read('dioramaSceneConstants.ts')
    code = '\n'.join((
        source.replace('export const ', 'const '),
        """
export function opacity(offset: number): number { return resolveNeighborLineOpacity(offset); }
export function outgoing(offset: number): number { return resolveOutgoingLineOpacity(offset); }
export function envelope(current: number, target: number, attack: number, release: number, delta: number): number {
    return stepEnvelope(current, target, attack, release, delta);
}
export function smooth(t: number): number { return smoothstep01(t); }
"""))
    inputs = [('opacity', [x]) for x in range(-5, 6)]
    inputs += [('outgoing', [x]) for x in range(-5, 6)]
    inputs += [('smooth', [x / 10 for x in range(-5, 16)])]
    inputs += [('envelope', [100, 9007199254740992, -1, {'$num':'NaN'}, -.30000000000000004]),
               ('envelope', [0, 1, -1, 2, 1])]
    for delta in [-709.782712893384, -709.7827128933841, 745.1332191019411, -0., .34657359027997265]:
        inputs.append(('envelope', [0, 1, 1, 1, delta]))
    for attack, release in [(14,4.5), (12,2.2), (18,3.5)]:
        for dt in [1/30, 1/60, 1/120]:
            for start in [0, 1]:
                inputs.append(('envelope', [start, 1-start, attack, release, dt]))
    for current in [0, .2, .8, 1]:
        for target in [0, .3, 1.2, -0.2]:
            for delta in [0, .016, .1, 1, 4]:
                inputs.append(('envelope', [current, target, 3, .7, delta]))
    return code, inputs


def tune(read):
    stage = read("stage.ts")
    lyrics = read("lyrics.ts")
    code = '\n'.join((
        part(read("grid.ts"), "export function noise").replace("export function ", "function "),
        part(stage, "const WALK_SPEED", "export const hillGround"),
        part(lyrics, "const CATCH_UP", "/** Left edge of a banner"),
        """
export function spatial(x: number, y: number): number { return noise(x, y); }
export function heightAt(x: number, seed: number): number { return terrain(x, seed); }
export function route(scene: number, walk: number): number[] {
    // The three walking scripts. Flight is a separate branch in stage().
    const id = scene === 1 ? 1 : scene === 2 ? 2 : 3;
    const a = actorAt(scripts[id], id === 3 ? 2.6 : 3, walk);
    return [a.x, ['walk','type','listen','tea','guitar','look','warm'].indexOf(a.act), a.dir, a.time, a.left];
}
export function glide(start: number, spawn: number, width: number, now: number, cols: number, speed: number): number {
    return caughtUp({ start, spawn, width } as Banner, now, cols, speed);
}
"""))
    inputs = []
    for x in [-2**53, -4294967297, -4096.75, -1.25, -.5, -.01, 0, .5, 1, 1.125, 2**31, 2**32+3, 2**53-1, 1e30, 1e300]:
        for y in [-2**32, -11.3, 0, 5, 9, 15, 539]:
            inputs += [('spatial',[x,y]), ('heightAt',[x,y])]
    for scene in [1, 2, 3]:
        for t in [-130,-1.4,-.2,0,1/30,8.16,11.7,12,13.9999,14,18,24,68,103,1800,1e20]:
            inputs.append(('route',[scene,t]))
    for cols in [1,60,120,213,380]:
        for offset in [-.8,-.6,-.25,0,.1,1]:
            for width in [10,cols-8,cols+5]:
                for lead in [0,1,4]:
                    inputs.append(('glide',[3,3-lead,width,3+offset,cols,cols/13]))
    for num in ['NaN','Infinity','-Infinity','-0']:
        marker = {'$num':num}
        for name, args in [('glide',[5,3,70,4.9,120,18]),('route',[2,10]),('heightAt',[.5,7]),('spatial',[-1,2])]:
            for i in range(len(args)):
                inputs.append((name,args[:i]+[marker]+args[i+1:]))
    return code, inputs


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('src', type=Path, help="Folia checkout at " + REV)
    parser.add_argument('out', type=Path, help="isolated verification workspace")
    parser.add_argument('style', choices=['tune','diorama','miro','pendolo','fume','fumedetail'])
    a = parser.parse_args()
    folder = a.src / "src/components/visualizer" / ("fume" if a.style == "fumedetail" else a.style)
    code, inputs = globals()[a.style](lambda name: (folder/name).read_text(encoding='utf-8'))
    a.out.mkdir(exist_ok=True, parents=True)
    (a.out/'package.json').write_text('{"name":"folia-parity","type":"module"}\n')
    (a.out/(a.style+'.ts')).write_text('// Folia '+REV+' (AGPL-3.0)\n'+code, encoding='utf-8')
    (a.out/(a.style+'.jsonl')).write_text(''.join(
        json.dumps(dict(fn=fn, args=args))+'\n' for fn,args in inputs), encoding='utf-8')
