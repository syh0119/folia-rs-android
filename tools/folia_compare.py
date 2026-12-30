"""Side-by-side, native and reference-only deltas. Diagnostic, not an acceptance threshold."""
from pathlib import Path
import json
import sys
from PIL import Image, ImageChops, ImageStat

root,style=Path(sys.argv[1]),sys.argv[2]
rows=[(896,512,'first'),(896,512,'next'),(512,896,'first'),(512,896,'day'),(896,512,'day'),(896,512,'end'),(512,896,'next'),(512,896,'end')]
if style == 'miro':
    rows += [(896,512,'translated'),(512,896,'translated')]
if style in ('tune', 'tune-player'):
    cases = json.loads(Path(__file__).with_name('folia_tune_cases.json').read_bytes())
    names = [case['name'] for case in cases]
    rows = [(w, h, name) for name in names for w, h in ((896, 512), (512, 896))]
out = Image.new('RGB',(1356,len(rows)*264),(62,63,68))
metrics = []
for row,(w,h,x) in enumerate(rows):
    stem=root/f'{style}-{w}x{h}-{x}'
    if not stem.with_suffix('.png').exists():
        raise FileNotFoundError(stem.with_suffix('.png'))
    a=Image.open(stem.with_suffix('.png')).convert('RGB')
    if a.size != (w,h):
        raise ValueError(f'wrong reference size at {stem}: {a.size}')
    b=Image.frombytes('RGBA',(w,h),stem.with_suffix('.rgba').read_bytes()).convert('RGB')
    d=ImageChops.difference(a,b)
    mae=sum(ImageStat.Stat(d).mean)/3
    def mask(im):
        return im.convert('L').point(lambda c: 255 if (c<170 if x=='day' else c>85) else 0)
    ma,mb=mask(a),mask(b)
    union=ImageChops.lighter(ma,mb).histogram()[255]
    overlap=ImageChops.darker(ma,mb).histogram()[255]/max(1,union)
    metrics.append((mae, overlap))
    print(f'{w} {x:5} MAE {mae:5.2f} IoU {overlap:.3f} bbox {ma.getbbox()} {mb.getbbox()}')
    if row==0 and '--ascii' in sys.argv:
        for pic in [a,b]:
            im=pic.convert('L').resize((100,28))
            for j in range(28):
                line=''.join(' .:-+=#%*'[min(8,max(0,(im.getpixel((i,j))-10)//5))] for i in range(100))
                if line.strip():print(line)
    if row < len(rows):
        for col,pic in enumerate((a,b,d.point(lambda v:min(v*3,255)))):
            pic.thumbnail((448,256))
            out.paste(pic,(col*452+(448-pic.width)//2,row*264))
out.save(root.parent/(style+'-compare.png'))
if style in ('tune', 'tune-player'):
    for label, values in zip(('MAE', 'IoU'), zip(*metrics)):
        print(f'{style} {len(rows)} frames {label} min {min(values):.6f} mean {sum(values)/len(values):.6f} max {max(values):.6f}')
