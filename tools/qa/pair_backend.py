"""Pair the frozen 0.2 results and the current release evaluator, locally.
Usage from the project root: python -B tools/qa/pair_backend.py NEW_DIR PATH_TO_EVALUATE_EXE
Pillow independently reopens every result. No QA images are written by Python.
"""
import csv
import hashlib
import json
from pathlib import Path
import secrets
import subprocess
import sys

from PIL import Image
import quality as qa
from engine_bench import samples

CONTROL = qa.LAB / 'baseline-0.2.0'
EXE = CONTROL / 'bin/evaluate.exe'
CAPS = [50,100,137,200,500]
REGIONS = { 'photo':(809,1770,344,300), 'pass':(474,320,356,169),
            'screen':(361,350,370,202), 'lake':(1407,914,335,209), 'color':(37,103,235,189) }
FILES = {k:qa.LAB/v for k,v in qa.INPUTS.items()}
FILES.update({k:v for k,v in samples().items() if k in ('lake','color')})
qa.INPUTS.update(FILES)
def read(path):
    with path.open(encoding='utf-8-sig',newline='') as f:
        return list(csv.DictReader(f))

def key(r):
    return (r['sample'], int(r['kb']), r['requested'])

def run(exe,out):
    subprocess.run([exe,out,'--suite','auto,jpg,png,webp',','.join(map(str,CAPS))],check=True,
                   stdout=subprocess.DEVNULL)
    return out

def extra(exe,out,name):
    subprocess.run([exe,out,FILES[name],'auto',','.join(map(str,CAPS))],check=True,
                   stdout=subprocess.DEVNULL)
    return [dict(r,sample=name) for r in read(out/'results.csv')]

def check(r):
    path=Path(r['path'])
    src=FILES[r['sample']]
    fmt,image=qa.load(path)
    _,ref=qa.load(src)
    assert not getattr(image,'is_animated',False)
    assert r['format']==fmt==Image.registered_extensions()[path.suffix.lower()]
    assert path.stat().st_size==int(r['bytes'])<int(r['kb'])*1000
    assert qa.sha(path)==r['sha256'] and qa.sha(src)==r['source_sha256']
    assert (r['reuse']=='true') == path.samefile(src)
    assert (int(r['width']),int(r['height']))==image.size
    if r['requested']!='auto':
        assert fmt=={'jpg':'JPEG','png':'PNG','webp':'WEBP'}[r['requested']]
    w,h=ref.size
    x,y=image.size
    assert x<=w and y<=h and abs(x*h-y*w)<=max(w,h)
    if r['sample']=='alpha':
        assert fmt!='JPEG' and image.size==ref.size
        assert image.getchannel('A').tobytes()==ref.getchannel('A').tobytes()

def matrix(folder):
    rows=read(folder/'results.csv')
    errors=read(folder/'errors.csv')
    assert len(rows)==69 and len(errors)==11
    assert {key(row) for row in errors}=={
        *(('photo',k,'png') for k in CAPS), ('pass',50,'png'), *(('alpha',k,'jpg') for k in CAPS)}
    assert {key(r) for r in rows+errors}=={
        (name,k,mode) for name in ('photo','pass','screen','alpha') for k in CAPS
        for mode in ('auto','jpg','png','webp')}
    for row in rows:
        check(row)
    assert not list(folder.glob("*.tmp"))
    assert len([p for p in folder.iterdir() if p.suffix!='.csv']) == sum(r['reuse']=='false' for r in rows)
    return rows

def main(out,candidate):
    assert qa.sha(EXE)=='0ea1b48356d5c0faf9674b3317671e6369cabbf5527bfc2ed15d880c7dfece1c'
    out.mkdir()
    (out/'blind').mkdir()
    hashes={name:qa.sha(path) for name,path in FILES.items()}
    old=matrix(CONTROL/'regression')
    new=matrix(run(candidate,out/'matrix'))
    print('Reopened and checked 2 x 69 results. Matched 2 x 11 expected refusals.',flush=True)
    for name in ('lake','color'):
        control=extra(EXE,out/(name+'-02'),name)
        current=extra(candidate,out/(name+'-03'),name)
        for r in control+current:
            check(r)
        old+=control
        new+=current
    assert {key(r) for r in old}=={key(r) for r in new}
    lookup={key(r):r for r in old}
    cache={}
    def score(row):
        k=(row['sample'],row['sha256'])
        if k not in cache:
            cache[k]=qa.audit(row['sample'],row['kb'],row['requested'],Path(row['path']),row)[8:12]
        return cache[k]
    columns='sample kb requested identical'.split()
    for version in ['old','new']:
        columns.extend(version+'_'+k for k in 'format bytes width height setting full view gradient grad_rmse sha256'.split())
    columns+=['delta_full','delta_view']
    with (out/'quality.csv').open('x',newline='',encoding='utf8') as dest, \
         (out/'regressions.csv').open('x',newline='',encoding='utf8') as losses, \
         (out/'key.csv').open('x',newline='') as labels:
        w=csv.writer(dest)
        lower=csv.writer(losses)
        k=csv.writer(labels)
        w.writerow(columns)
        lower.writerow(columns)
        k.writerow(['file','A','B'])
        for row in new:
            sample,cap,mode=key(row)
            before=lookup[key(row)]
            same=before['sha256']==row['sha256']
            a,b=score(before),score(row)
            array=[sample,cap,mode,same]
            for record,rating in ((before,a),(row,b)):
                array += [record[x] for x in ('format','bytes','width','height','setting')]
                array += list(rating)+[record['sha256']]
            df=round(b[0]-a[0],4)
            dv=round(b[1]-a[1],4)
            array.extend([df,dv])
            w.writerow(array)
            if df<0 or dv<0:
                lower.writerow(array)
                losses.flush()
            if mode=='auto' and sample in REGIONS:
                left,right=[('0.2',before),('0.3',row)][::(1 if secrets.randbits(1) else -1)]
                file=f'{sample}-{cap}.png'
                subprocess.run([CONTROL/'bin/detail.exe',out/'blind'/file,
                    *map(str,REGIONS[sample]),FILES[sample],left[1]['path'],right[1]['path']],check=True)
                k.writerow([file,left[0],right[0]])
                labels.flush()
            print(sample,cap,mode,row['format'],row['bytes'],df,dv,flush=True)
            dest.flush()
    assert hashes=={name:qa.sha(path) for name,path in FILES.items()}
    with (out/'hashes.json').open('x') as f:
        json.dump(dict(inputs=hashes,control=qa.sha(EXE),candidate=qa.sha(candidate)),f,indent=2)

if __name__=='__main__':
    main(Path(sys.argv[1]).resolve(),Path(sys.argv[2]).resolve())
