"""Run Pillow checks for every row from engine_bench. Score distinct bytes once."""
import csv
import sys
from pathlib import Path
import quality as q
from engine_bench import samples

def main(out):
    q.INPUTS.update(samples())
    scores={}
    with (out/'scored.csv').open('x',newline='',encoding='utf-8') as dest:
        writer=csv.writer(dest)
        writer.writerow('case build sample kb format bytes width height pixels_pct original_grid view_1080 gradient gradient_rmse sha256'.split())
        with (out/'raw.csv').open(encoding='utf-8-sig') as src:
            for row in csv.DictReader(src):
                path = Path(row['path'])
                sample = row['sample']
                kb = float(row['kb'])
                key = sample,row['sha256']
                assert q.sha(path)==key[1] and path.stat().st_size==int(row['bytes'])<kb*1000
                fmt,im = q.load(path)
                assert fmt==row['format']==q.Image.registered_extensions()[path.suffix.lower()]
                assert im.size==(int(row['width']),int(row['height']))
                if key not in scores:
                    scores[key] = q.audit(sample,kb,'',path)[3:]
                if row['run']=='1':
                    result=[row['case'],row['build'],sample,row['kb'],*scores[key]]
                    print(*result[:-3],flush=True)
                    writer.writerow(result)
                    dest.flush()
if __name__=='__main__':
    main(Path(sys.argv[1]))
