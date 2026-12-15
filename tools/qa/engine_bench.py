"""Alternate Windows engine builds, one fresh process per case, including save.

python -B tools/qa/engine_bench.py NEW_DIR label=path.exe other=path.exe --matrix jpeg
Retains every accepted output for independent decoding. No GUI or registry use.
"""
import argparse
import csv
import ctypes as c
from ctypes import wintypes as w
import hashlib
import os
from pathlib import Path
import statistics
import subprocess
import time

ROOT = Path(__file__).resolve().parents[2]
LAB = ROOT / ".lab"
MIB = 1048576
class Counters(c.Structure):
    _fields_ = [('cb',w.DWORD),('faults',w.DWORD),('peak_ws',c.c_size_t),
                ('ws',c.c_size_t),('quota',c.c_size_t*4),('commit',c.c_size_t),
                ('peak_commit',c.c_size_t),('private',c.c_size_t)]
kernel = c.WinDLL("kernel32", use_last_error=True)
memory = kernel.K32GetProcessMemoryInfo
memory.argtypes = (w.HANDLE,c.POINTER(Counters),w.DWORD)
memory.restype = w.BOOL
times = kernel.GetProcessTimes
times.argtypes = [w.HANDLE] + [c.POINTER(w.FILETIME)]*4
times.restype = w.BOOL

def run(command,profile=""):
    tic = time.perf_counter()
    with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          creationflags=subprocess.CREATE_NO_WINDOW, text=True,
                          encoding="utf-8", errors="replace", cwd=ROOT,
                          env={**os.environ, "IMAGEIN_QA_WEBP":profile}) as p:
        info=Counters()
        info.cb=c.sizeof(info)
        ws=private=commit=0
        while p.poll() is None:
            if memory(int(p._handle),c.byref(info),info.cb):
                ws=max(ws,info.peak_ws)
                private=max(private,info.private)
                commit=max(commit,info.peak_commit)
            try:
                p.wait(timeout=0.002)
            except subprocess.TimeoutExpired:
                pass
        elapsed = (time.perf_counter()-tic)*1000
        out,err = p.communicate()
        if p.returncode:
            raise RuntimeError((command,out,err))
        cpu = [w.FILETIME() for _ in range(4)]
        if not times(int(p._handle), *map(c.byref,cpu)):
            raise c.WinError(c.get_last_error())
        cpu_ms = sum((t.dwHighDateTime*2**32+t.dwLowDateTime)/10000 for t in cpu[2:])
    return dict(cpu_ms=round(cpu_ms,2), wall_ms=round(elapsed,2),
                peak_ws_mib=round(ws/MIB,2), sampled_private_mib=round(private/MIB,2),
                peak_commit_mib=round(commit/MIB,2))

def samples():
    result = dict(photo=LAB/'Flowers.jpg',passcard=LAB/'Field School.png',
                  screen=LAB/'dawn.png',alpha=LAB/'Signature.png',
                  type=LAB/'v03/holdouts/fixtures/tiny-type.png')
    registry = ROOT/'.tools/cargo/registry/src'
    for name,file in [('lake','webp-0.3.1/assets/lake.jpg'),
                      ('color','jpegli-rs-0.12.0/tests/images/1.png')]:
        found = next(registry.glob('*/'+file),None)
        if found: result[name] = found
    return result

def hashfile(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()

MATRICES = {
    "jpeg": [('photo',500,'auto'),('lake',500,'auto'),('photo',200,'auto'),
             ('lake',200,'auto'),('photo',200,'jpg','--keep'),('screen',200,'jpg'),
             ('color',200,'jpg')],
    "webp": [('photo',50,'auto'),('photo',100,'auto'),('photo',137,'auto'),
             ('photo',200,'webp'),('photo',200,'auto','--keep'),
             ('lake',50,'auto'),('lake',200,'webp')],
    # Include a failure to fit exact colors before falling back to lossy.
    "type": [('type',n,'auto') for n in (30,50,100,137)],
    "main": [('photo',n,'auto') for n in (50,100,137,200,500)] +
            [('lake',200,'auto'),('lake',500,'auto'),('photo',200,'auto','--keep'),
             ('screen',200,'auto'),('passcard',137,'auto'),('alpha',200,'auto')],
}
def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('dir',type=Path)
    parser.add_argument('builds',nargs='+')
    parser.add_argument('--matrix',choices=MATRICES,default='main')
    parser.add_argument('--runs',type=int,default=5)
    args=parser.parse_args()
    out=args.dir.resolve()
    out.mkdir()
    builds = [(k,Path(path).resolve()) for k,path in
              (value.split('=',1) for value in args.builds)]
    files=samples()
    numbers='open_ms fit_ms save_ms cpu_ms wall_ms peak_ws_mib sampled_private_mib peak_commit_mib'.split()
    fields='case build run sample kb format setting bytes width height sha256'.split()+numbers+['path']
    with (out/'raw.csv').open('x',newline='',encoding='utf-8') as raw, \
         (out/'medians.csv').open('x',newline='',encoding='utf-8') as agg:
        write=csv.DictWriter(raw,fields)
        med=csv.DictWriter(agg,fields)
        write.writeheader()
        med.writeheader()
        for sample,kb,mode,*switches in MATRICES[args.matrix]:
            tag='-'.join([sample,str(kb),mode]+[s.lstrip('-') for s in switches])
            src=files[sample]
            before=hashfile(src)
            rows={name:[] for name,_ in builds}
            for i in range(args.runs):
                for name,exe in builds[i%len(builds):]+builds[:i%len(builds)]:
                    run_dir=out/f'{tag}-{name}-{i+1}'
                    m=run([exe,run_dir,src,mode,str(kb),*switches],name)
                    with (run_dir/'results.csv').open(encoding='utf-8-sig') as f:
                        row,=csv.DictReader(f)
                    assert int(row['bytes']) < kb*1000 and row['source_sha256']==before
                    assert hashfile(row['path']) == row['sha256']
                    row.update(case=tag,build=name,run=i+1,sample=sample,**m)
                    row={key:row[key] for key in fields}
                    rows[name].append(row)
                    write.writerow(row)
                    raw.flush()
            assert hashfile(src)==before
            for name,events in rows.items():
                assert len({e['sha256'] for e in events})==1
                row=events[0].copy()
                row['run']='median'
                for k in numbers:
                    row[k]=round(statistics.median(float(e[k]) for e in events),2)
                med.writerow(row)
                agg.flush()
                print(tag,name,*[row[k] for k in ('bytes','setting',*numbers)],flush=True)
if __name__=='__main__':
    main()
