"""Compare decoder-side scaling with full decode in fresh processes.
Usage: python -B tools/qa/thumb_check.py NEW_DIR path/to/thumbnail.exe
"""
from pathlib import Path
import csv
import statistics
import sys
from engine_bench import run, samples, LAB, hashfile

def main(output, exe):
    output.mkdir()
    fixtures=samples()
    fixtures['webp']=LAB/'v02/keep-final/custom-200-auto.webp'
    fields='sample mode run peak_ws_mib sampled_private_mib peak_commit_mib cpu_ms wall_ms'.split()
    with (output/'raw.csv').open('x',newline='') as raw, (output/'medians.csv').open('x',newline='') as out:
        write=csv.DictWriter(raw,fields)
        med=csv.DictWriter(out,fields)
        write.writeheader()
        med.writeheader()
        for name in ['photo','lake','webp','passcard']:
            events={'scaled':[],'full':[]}
            before=hashfile(fixtures[name])
            for i in range(5):
                for mode in list(events)[::(1 if i%2==0 else -1)]:
                    cmd=[exe,fixtures[name],'384']+(['--full'] if mode=='full' else [])
                    row=run(cmd)
                    row.update(sample=name,mode=mode,run=i+1)
                    write.writerow(row)
                    events[mode].append(row)
            for mode,items in events.items():
                m=dict(sample=name,mode=mode,run='median')
                for k in fields[3:]:
                    m[k]=statistics.median(row[k] for row in items)
                med.writerow(m)
                print(name,mode,m['peak_ws_mib'],m['cpu_ms'],m['wall_ms'],flush=True)
            assert hashfile(fixtures[name])==before
if __name__=='__main__':
    main(Path(sys.argv[1]),Path(sys.argv[2]).resolve())
