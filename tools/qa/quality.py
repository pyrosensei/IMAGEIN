"""Audit evaluate's CSV with Pillow, NumPy and the optional QA metric binary.
Only reads images. Writes a separate CSV, never a release artifact.
Usage: python tools/qa/quality.py DIR [--baseline DIR] [--only auto jpg ...]
"""
import argparse
import csv
import hashlib
from pathlib import Path
import subprocess

import numpy as np
from PIL import Image, ImageOps

ROOT = Path(__file__).resolve().parents[2]
LAB = ROOT / '.lab'
METRIC = ROOT / 'target/metric/release/imagein-score.exe'
INPUTS = {'photo': 'Flowers.jpg', 'pass': 'Field School.png',
          'screen': 'dawn.png', 'alpha': 'Signature.png'}
REGIONS = {'photo': (360, 1000, 1584, 2224), 'pass': (480, 310, 978, 498),
           'screen': (366, 350, 735, 552)}


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load(path):
    with Image.open(path) as image:
        fmt = image.format
        assert not getattr(image, 'is_animated', False)
        oriented = ImageOps.exif_transpose(image)
        oriented.load()
        return fmt, oriented.convert('RGBA')


def on_white(image):
    bg = Image.new('RGBA', image.size, 'white')
    return Image.alpha_composite(bg, image).convert('RGB')


def view(image, size):
    return image if image.size == size else image.resize(size, Image.Resampling.LANCZOS)


def score(a, b):
    assert a.size == b.size
    command = [str(METRIC), *map(str, a.size)]
    return float(subprocess.check_output(command, input=a.tobytes()+b.tobytes()))


def edges(a, b, region):
    # True-gradient projection in a fixed region, not the total amount of
    # high-frequency noise. A value >1 could also be oversharpening.
    def gradients(im):
        data = np.array(im.crop(region).convert('L'), dtype=np.float32)
        return np.concatenate((np.diff(data).ravel(), np.diff(data, axis=0).ravel()))
    x, y = gradients(a), gradients(b)
    mask = np.abs(x) > 6
    x, y = x[mask], y[mask]
    if not len(x):
        return '', ''
    return round(float(np.sum(x*y)/np.sum(x*x)), 4), round(float(np.sqrt(np.mean((x-y)**2))), 3)


def audit(sample, kb, requested, path, record=None):
    src = LAB / INPUTS[sample]
    fmt, out = load(path)
    _, before = load(src)
    n = path.stat().st_size
    assert 0 < n < float(kb)*1000
    assert Image.registered_extensions()[path.suffix.lower()] == fmt
    if record:
        assert record['format'] == fmt and int(record['bytes']) == n
        assert (int(record['width']), int(record['height'])) == out.size
        assert record['sha256'] == sha(path) and record['source_sha256'] == sha(src)
    w, h = before.size
    x, y = out.size
    assert x <= w and y <= h and abs(x*h-y*w) <= max(w, h)
    if sample == 'alpha' and fmt in ('PNG','WEBP'):
        assert out.getchannel('A').getextrema()[0] == 0
        if before.size == out.size:
            assert out.getchannel('A').tobytes() == before.getchannel('A').tobytes()
    ref = on_white(before)
    copy = on_white(out)
    full = view(copy, ref.size)
    quality = score(ref, full)
    scale = min(1, 1080/max(w,h))
    small = round(w*scale), round(h*scale)
    reduced = quality if small == ref.size else score(view(ref, small), view(copy, small))
    detail, error = edges(ref, full, REGIONS.get(sample, (0,0,w,h)))
    return [sample, kb, requested, fmt, n, x, y, round(100*x*y/(w*h),1),
            quality, reduced, detail, error, sha(path)]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('dir', type=Path)
    parser.add_argument('--baseline', type=Path)
    parser.add_argument('--only', nargs='+')
    parser.add_argument('--out', default='quality.csv')
    args = parser.parse_args()
    cache = {}
    with (args.dir / args.out).open('x', newline='', encoding='utf8') as out:
        writer = csv.writer(out)
        writer.writerow('sample kb requested format bytes width height pixels_pct original_grid view_1080 gradient gradient_rmse sha256'.split())
        def log(row):
            print(*row[:-1], flush=True)
            writer.writerow(row)
            out.flush()
        if args.baseline:
            for sample in ('photo', 'pass', 'screen'):
                for kb in (50,100,137,200,500):
                    log(audit(sample, kb, 'v0.1', args.baseline / f'{sample}-{kb}.jpg'))
        with (args.dir / 'results.csv').open(encoding='utf-8-sig') as src:
            for row in csv.DictReader(src):
                sample, kb, mode = row['sample'], row['kb'], row['requested']
                if args.only and mode not in args.only:
                    continue
                digest = sample, row['sha256']
                if digest not in cache:
                    cache[digest] = audit(sample,kb,mode,Path(row['path']),row)
                else:
                    path = Path(row['path'])
                    assert sha(path) == digest[1] and path.stat().st_size < float(kb)*1000
                log([sample,kb,mode,*cache[digest][3:]])


if __name__ == '__main__':
    main()
