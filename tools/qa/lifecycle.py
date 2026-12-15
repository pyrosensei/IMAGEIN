"""Measure retention at session boundaries. Run from a local IMAGEIN build.
python -B tools/qa/lifecycle.py NEW_DIR stock=... new=... [--runs 5]
"""
from engine_bench import run, samples, hashfile
from quality import load, Image
from pathlib import Path
from statistics import median
import argparse
import csv

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dir",type=Path)
    parser.add_argument("builds",nargs="+")
    parser.add_argument("--runs",type=int,default=5)
    parser.add_argument("--short",action='store_true')
    args=parser.parse_args()
    out=args.dir.resolve()
    out.mkdir()
    builds = [(k,Path(path).resolve()) for k,path in
              (value.split('=',1) for value in args.builds)]
    cases = [('photo',200,1),('photo',500,1),('lake',500,1),
             ('passcard',137,1),('screen',200,1),('photo',200,5)]
    if args.short: cases=cases[:2]+[cases[-1]]
    fields = 'case build run cycle stage elapsed_ms cpu_ms ws_mib private_mib peak_ws_mib peak_commit_mib bytes combined_private_sample_mib process_cpu_ms wall_ms'.split()
    with (out/'raw.csv').open('x',newline='') as raw,(out/'medians.csv').open('x',newline='') as agg:
        wr=csv.DictWriter(raw,fields)
        med=csv.DictWriter(agg,fields)
        wr.writeheader()
        med.writeheader()
        for name,kb,cycles in cases:
            tag=f'{name}-{kb}-x{cycles}'
            src=samples()[name]
            original=hashfile(src)
            data={}
            seen={}
            for i in range(args.runs):
                for label,exe in builds[i%len(builds):]+builds[:i%len(builds)]:
                    dest=out/f'{tag}-{label}-{i+1}'
                    proc=run([exe,dest,src,str(kb),str(cycles)])
                    with (dest/'lifetime.csv').open() as f:
                        rows=list(csv.DictReader(f))
                    assert len(rows)==cycles*2+2
                    assert rows[-1]['stage']=='cancelled' and rows[-2]['stage']=='saved'
                    exports=list(dest.glob('result-*'))
                    assert len(exports)==cycles and not list(dest.glob('*.tmp'))
                    for path in exports:
                        fmt,image=load(path)
                        assert image.width>0 and image.height>0
                        assert fmt==Image.registered_extensions()[path.suffix]
                        assert path.stat().st_size==int(rows[-2]['bytes'])<kb*1000
                        digest=hashfile(path)
                        assert seen.setdefault(label,digest)==digest
                    for row in rows:
                        row.update(case=tag, build=label,run=i+1,process_cpu_ms=proc['cpu_ms'],
                            wall_ms=proc['wall_ms'],combined_private_sample_mib=proc['sampled_private_mib'])
                        wr.writerow(row)
                        data.setdefault((label,row['cycle'],row['stage']),[]).append(row)
                    raw.flush()
            assert hashfile(src)==original
            for key,rows in data.items():
                m=rows[0].copy()
                for k in fields[5:]:
                    m[k]=round(median(float(r[k]) for r in rows),2)
                m['run']='median'
                med.writerow(m)
                if m['stage'] in ('prepared','saved','cancelled') and int(m['cycle'])==cycles:
                    print(tag,*key,*[m[k] for k in fields[5:11]],flush=True)
            agg.flush()
if __name__=='__main__':
    main()
