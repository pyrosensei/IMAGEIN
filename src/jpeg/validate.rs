//! Validate scan structure and entropy before a decoded JPEG may be reused.
//! A valid EOI is not proof that all MCUs were present.
use super::{Reader, Scan, Segments, Table, parse_tables, word};
use crate::check;
use std::sync::atomic::AtomicBool;

struct Component {
    id: u8,
    x: usize,
    y: usize,
    grid: usize,
    precision: [u8; 64],
    // One bit per coefficient tells a refinement scan which positions
    // consume correction bits, without storing any coefficient values.
    nonzero: Vec<u64>,
}
struct Frame {
    components: Vec<Component>,
    interleaved: usize,
    progressive: bool,
}

impl Frame {
    fn parse(p: &[u8], progressive: bool) -> Option<Self> {
        let height = word(p.get(1..)?)?;
        let width = word(p.get(3..)?)?;
        if width == 0
            || height == 0
            || width.max(height) > 8192
            || width.checked_mul(height)? > 32_000_000
            || !matches!(p.get(5)?, 1 | 3 | 4)
            || p.len() != 6 + 3 * p[5] as usize
        {
            return None;
        }
        let (mut mx, mut my) = (1, 1);
        let mut components: Vec<Component> = Vec::new();
        for &[id, sampling, table] in p[6..].as_chunks::<3>().0 {
            let x = (sampling >> 4) as usize;
            let y = (sampling & 15) as usize;
            if x == 0
                || y == 0
                || x.max(y) > 4
                || table > 3
                || components.iter().any(|c| c.id == id)
            {
                return None;
            }
            mx = mx.max(x);
            my = my.max(y);
            components.push(Component {
                id,
                x,
                y,
                grid: 0,
                precision: [u8::MAX; 64],
                nonzero: Vec::new(),
            });
        }
        for c in &mut components {
            c.grid = width
                .checked_mul(c.x)?
                .div_ceil(8 * mx)
                .checked_mul(height.checked_mul(c.y)?.div_ceil(8 * my))?;
        }
        let interleaved = width
            .div_ceil(8 * mx)
            .checked_mul(height.div_ceil(8 * my))?;
        Some(Self {
            components,
            interleaved,
            progressive,
        })
    }

    fn select(&mut self, p: &[u8]) -> Option<Scan> {
        let n = *p.first()? as usize;
        if !(1..=self.components.len()).contains(&n) || p.len() != 4 + 2 * n {
            return None;
        }
        let &[start, end, approximation] = p.last_chunk::<3>()?;
        let (prev, next) = (approximation >> 4, approximation & 15);
        if self.progressive {
            if start > end
                || end > 63
                || (start == 0 && end != 0)
                || (start != 0 && n != 1)
                || prev > 13
                || next > 13
                || (prev != 0 && prev != next + 1)
            {
                return None;
            }
        } else if [start, end, approximation] != [0, 63, 0] {
            return None;
        }
        let mut mcus = self.interleaved;
        let mut blocks = Vec::new();
        let mut selected = [false; 4];
        for &[id, table] in p[1..1 + 2 * n].as_chunks::<2>().0 {
            let idx = self.components.iter().position(|c| c.id == id)?;
            if std::mem::replace(&mut selected[idx], true) {
                return None;
            }
            let c = &mut self.components[idx];
            let dc = (table >> 4) as usize;
            let ac = (table & 15) as usize;
            if ac > 3 || dc > 3 || (start > 0 && c.precision[0] == u8::MAX) {
                return None;
            }
            for stage in &mut c.precision[start as usize..=end as usize] {
                let expected = if prev == 0 { u8::MAX } else { prev };
                if *stage != expected {
                    return None;
                }
                *stage = next;
            }
            let count = if n == 1 {
                mcus = c.grid;
                1
            } else {
                c.x * c.y
            };
            if blocks.len() + count > 10 {
                return None;
            }
            blocks.extend(std::iter::repeat_n((dc, 4 + ac), count));
        }
        Some(Scan { mcus, blocks })
    }
}

pub(super) fn check_scans(data: &[u8], cancel: &AtomicBool) -> Option<()> {
    let mut seg = Segments::new(data)?;
    let mut tables: [Option<Table>; 8] = Default::default();
    let mut interval = 0;
    let mut frame: Option<Frame> = None;
    while !seg.rest.starts_with(&[255, 217]) {
        check(cancel).ok()?;
        let (tag, p) = seg.next()?;
        match tag {
            0xc0..=0xc2 => {
                if frame.is_some() {
                    return None;
                }
                frame = Some(Frame::parse(p, tag == 0xc2)?);
            }
            0xc4 => parse_tables(p, &mut tables)?,
            0xdd if p.len() == 2 => interval = word(p)?,
            0xdd => return None,
            0xda => {
                let current = frame.as_mut()?;
                let scan = current.select(p)?;
                let mut stream = Reader::new(seg.rest);
                if current.progressive {
                    let &[ss, se, approx] = p.last_chunk::<3>()?;
                    let mask = if ss > 0 {
                        let c = current.components.iter_mut().find(|c| c.id == p[1])?;
                        if c.nonzero.is_empty() {
                            c.nonzero.try_reserve_exact(c.grid).ok()?;
                            c.nonzero.resize(c.grid, 0);
                        }
                        c.nonzero.as_mut_slice()
                    } else {
                        &mut [][..]
                    };
                    let mut band = Band {
                        start: ss,
                        end: se,
                        refinement: approx >> 4 != 0,
                        remaining: 0,
                        mask,
                    };
                    let mut reset = interval;
                    let mut index = 0;
                    for i in 0..scan.mcus {
                        if i % 128 == 0 {
                            check(cancel).ok()?
                        }
                        if interval != 0 && i == reset {
                            if band.remaining != 0 {
                                return None;
                            }
                            stream.restart(index)?;
                            index += 1;
                            reset += interval;
                        }
                        if ss == 0 {
                            for &(dc, _) in &scan.blocks {
                                let size = if band.refinement {
                                    1
                                } else {
                                    stream.symbol(tables[dc].as_ref()?)?
                                };
                                if size > 11 {
                                    return None;
                                }
                                stream.get(size)?;
                            }
                        } else {
                            let table = tables[scan.blocks[0].1].as_ref()?;
                            band.block(i, &mut stream, table)?;
                        }
                    }
                    if band.remaining != 0 {
                        return None;
                    }
                    stream.boundary()?;
                } else {
                    scan.walk(
                        &mut stream,
                        &tables,
                        interval,
                        cancel,
                        |_, _, _, _| Some(()),
                    )?;
                }
                seg.rest = stream.data;
            }
            _ => (),
        }
    }
    frame?
        .components
        .iter()
        .all(|c| c.precision[0] != u8::MAX)
        .then_some(())
}

/// ITU T.81 Annex G. For AC refinement, a zero run skips only positions
/// that were zero at the start of that block. Previously nonzero positions
/// consume one correction bit, including the tail of an EOB run.
struct Band<'a> {
    start: u8,
    end: u8,
    refinement: bool,
    remaining: usize,
    mask: &'a mut [u64],
}
impl Band<'_> {
    fn block(&mut self, index: usize, r: &mut Reader<'_>, table: &Table) -> Option<()> {
        let mask = self.mask.get_mut(index)?;
        let mut pos = self.start;
        while pos <= self.end && self.remaining == 0 {
            let token = r.symbol(table)?;
            let (zeros, size) = (token >> 4, token & 15);
            if size == 0 && zeros != 15 {
                self.remaining = (1usize << zeros) + r.get(zeros)? as usize;
                break;
            }
            if size > 10 || self.refinement && size > 1 {
                return None;
            }
            // The sign or magnitude precedes the correction bits.
            r.get(size)?;
            let mut skip = zeros;
            loop {
                if pos > self.end {
                    return None;
                }
                let bit = 1u64 << pos;
                pos += 1;
                if self.refinement && *mask & bit != 0 {
                    r.get(1)?;
                } else if skip == 0 {
                    // A 0xf0 symbol consumes 16 zeros without inserting one.
                    if size != 0 {
                        *mask |= bit;
                    }
                    break;
                } else {
                    skip -= 1;
                }
            }
        }
        if self.remaining != 0 {
            if self.refinement {
                while pos <= self.end {
                    if *mask & (1u64 << pos) != 0 {
                        r.get(1)?;
                    }
                    pos += 1;
                }
            }
            self.remaining -= 1;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jpeg::segment;

    /// An odd 17x9, 4:2:0 image in three non-interleaved sequential scans.
    /// Each block consumes one zero DC category bit and one AC EOB bit.
    fn planar_file() -> Vec<u8> {
        let mut data = vec![255, 216];
        segment(
            &mut data,
            0xc0,
            &[8, 0, 9, 0, 17, 3, 1, 0x22, 0, 2, 0x11, 0, 3, 0x11, 0],
        );
        let mut table = [0; 18];
        table[1] = 1;
        segment(&mut data, 0xc4, &table);
        table[0] = 16;
        segment(&mut data, 0xc4, &table);
        for id in 1..=3 {
            segment(&mut data, 0xda, &[1, id, 0, 0, 63, 0]);
            if id == 1 {
                data.push(0);
            }
            data.push(0x0f);
            data.push(255); // legal marker fill
        }
        data.extend([255, 217]);
        data
    }
    #[test]
    fn separate_scans_use_component_grids_and_honor_cancellation() {
        let bytes = planar_file();
        let running = AtomicBool::new(false);
        assert!(check_scans(&bytes, &running).is_some());
        assert!(check_scans(&bytes, &AtomicBool::new(true)).is_none());
        let mut short = bytes.clone();
        let y = short.windows(2).position(|v| v == [255, 218]).unwrap();
        short.remove(y + 10);
        assert!(check_scans(&short, &running).is_none());
        let mut duplicate = bytes;
        let cr = duplicate.windows(2).rposition(|v| v == [255, 218]).unwrap();
        duplicate[cr + 5] = 2;
        assert!(check_scans(&duplicate, &running).is_none());
    }
    #[test]
    fn byte_stuffing_keeps_the_real_entropy_and_excludes_the_marker() {
        let mut r = Reader::new(&[7, 255, 0, 9, 255, 255, 217]);
        assert_eq!(r.get(8), Some(7));
        assert_eq!(r.get(8), Some(255));
        assert_eq!(r.get(8), Some(9));
        assert!(r.get(1).is_none());
        assert!(r.boundary().is_some());
        assert_eq!(r.data, &[255, 217]);
    }
}
