//! m4b/m4a chapter readers: Nero "chpl" atoms and QuickTime chapter text tracks.
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

fn u32at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

fn children(buf: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let (mut out, mut i) = (vec![], 0usize);
    while i + 8 <= buf.len() {
        let sz = u32at(buf, i).unwrap_or(0) as usize;
        let t = [buf[i + 4], buf[i + 5], buf[i + 6], buf[i + 7]];
        let (head, size) = match sz {
            1 => (16, buf.get(i + 8..i + 16).map_or(0, |b| u64::from_be_bytes(b.try_into().unwrap()) as usize)),
            0 => (8, buf.len() - i),
            n => (8, n),
        };
        let Some(end) = i.checked_add(size) else { break; };
        if size < head || end > buf.len() { break; }
        out.push((t, &buf[i + head..end]));
        i = end;
    }
    out
}

fn find<'a>(buf: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    let mut cur = buf;
    for p in path {
        cur = children(cur).into_iter().find(|c| &c.0 == *p)?.1;
    }
    Some(cur)
}

fn read_moov(f: &mut File) -> Option<Vec<u8>> {
    let len = f.metadata().ok()?.len();
    let mut pos = 0u64;
    while pos.checked_add(8).is_some_and(|e| e <= len) {
        f.seek(SeekFrom::Start(pos)).ok()?;
        let mut h = [0u8; 8];
        f.read_exact(&mut h).ok()?;
        let mut size = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let mut head = 8u64;
        if size == 1 {
            let mut b = [0u8; 8];
            f.read_exact(&mut b).ok()?;
            size = u64::from_be_bytes(b);
            head = 16;
        } else if size == 0 {
            size = len - pos;
        }
        if size < head { return None; }
        if &h[4..8] == b"moov" {
            if size > 128_000_000 { return None; }
            let mut buf = vec![0u8; (size - head) as usize];
            f.read_exact(&mut buf).ok()?;
            return Some(buf);
        }
        pos = pos.checked_add(size)?;
    }
    None
}

fn chpl(buf: &[u8]) -> Option<Vec<(f32, String)>> {
    let mut d = match find(buf, &[b"udta", b"chpl"]) {
        Some(body) => body,
        None => {
            // Some muxers nest it differently: fall back to scanning for the atom name.
            let i = buf.windows(4).position(|w| w == b"chpl")?;
            buf.get(i + 4..)?
        }
    };
    let ver = *d.first()?;
    d = d.get(4..)?;
    if ver == 1 { d = d.get(4..)?; }
    let n = *d.first()? as usize;
    d = d.get(1..)?;
    let mut out = vec![];
    for _ in 0..n {
        let t = u64::from_be_bytes(d.get(0..8)?.try_into().ok()?);
        let l = *d.get(8)? as usize;
        out.push((t as f32 / 1e7, String::from_utf8_lossy(d.get(9..9 + l)?).to_string()));
        d = d.get(9 + l..)?;
    }
    Some(out)
}

/// Reads one QuickTime text track as chapters. Any malformed track yields `None`
/// so the caller can move on to the next one instead of giving up entirely.
fn qt_track(f: &mut File, trak: &[u8]) -> Option<Vec<(f32, String)>> {
    let hd = find(trak, &[b"mdia", b"hdlr"])?;
    let h = hd.get(8..12)?;
    if h != b"text" && h != b"sbtl" && h != b"subt" { return None; }
    let md = find(trak, &[b"mdia", b"mdhd"])?;
    let ts = if *md.first()? == 1 { u32at(md, 20)? } else { u32at(md, 12)? } as f64;
    if ts <= 0.0 { return None; }
    let stbl = find(trak, &[b"mdia", b"minf", b"stbl"])?;
    // sample start times
    let stts = find(stbl, &[b"stts"])?;
    let (mut starts, mut acc) = (vec![], 0u64);
    for k in 0..u32at(stts, 4)? as usize {
        for _ in 0..u32at(stts, 8 + 8 * k)? {
            starts.push(acc);
            acc += u32at(stts, 12 + 8 * k)? as u64;
            if starts.len() > 5000 { return None; }
        }
    }
    // sample sizes
    let stsz = find(stbl, &[b"stsz"])?;
    let (fixed, count) = (u32at(stsz, 4)?, u32at(stsz, 8)? as usize);
    if count > 5000 { return None; }
    let sizes: Vec<u32> = (0..count).map(|i| if fixed != 0 { Some(fixed) } else { u32at(stsz, 12 + 4 * i) }).collect::<Option<_>>()?;
    // Chapter titles are tiny; a huge size means a corrupt table (and would allocate gigabytes).
    if sizes.iter().any(|&s| s > 65_536) { return None; }
    // chunk offsets
    let offs: Vec<u64> = if let Some(c) = find(stbl, &[b"stco"]) {
        (0..u32at(c, 4)? as usize).map(|i| u32at(c, 8 + 4 * i).map(|v| v as u64)).collect::<Option<_>>()?
    } else {
        let c = find(stbl, &[b"co64"])?;
        (0..u32at(c, 4)? as usize)
            .map(|i| Some(u64::from_be_bytes(c.get(8 + 8 * i..16 + 8 * i)?.try_into().ok()?)))
            .collect::<Option<_>>()?
    };
    let stsc = find(stbl, &[b"stsc"])?;
    let runs: Vec<(u32, u32)> = (0..u32at(stsc, 4)? as usize)
        .map(|i| Some((u32at(stsc, 8 + 12 * i)?, u32at(stsc, 12 + 12 * i)?)))
        .collect::<Option<_>>()?;
    let (mut sample, mut sample_offs) = (0usize, vec![]);
    for (ci, &co) in offs.iter().enumerate() {
        let per = runs.iter().rev().find(|r| r.0 <= ci as u32 + 1)?.1;
        let mut o = co;
        for _ in 0..per {
            if sample >= sizes.len() { break; }
            sample_offs.push(o);
            o += sizes[sample] as u64;
            sample += 1;
        }
    }
    let mut out = vec![];
    for i in 0..starts.len().min(sample_offs.len()) {
        f.seek(SeekFrom::Start(sample_offs[i])).ok()?;
        let mut buf = vec![0u8; sizes[i] as usize];
        f.read_exact(&mut buf).ok()?;
        let l = if buf.len() >= 2 { u16::from_be_bytes([buf[0], buf[1]]) as usize } else { 0 };
        let body = buf.get(2..(2 + l).min(buf.len())).unwrap_or(&[]);
        let title = if body.starts_with(&[0xFE, 0xFF]) {
            let u: Vec<u16> = body[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&u)
        } else {
            String::from_utf8_lossy(body).to_string()
        };
        out.push(((starts[i] as f64 / ts) as f32, title.trim().to_string()));
    }
    Some(out)
}

fn quicktime(f: &mut File, moov: &[u8]) -> Option<Vec<(f32, String)>> {
    for (t, trak) in children(moov) {
        if &t != b"trak" { continue; }
        if let Some(out) = qt_track(f, trak) {
            if !out.is_empty() { return Some(out); }
        }
    }
    None
}

/// Chapters as (start seconds, title); empty when the file has none.
pub fn read_chapters(path: &Path) -> Vec<(f32, String)> {
    let mut v = (|| {
        let mut f = File::open(path).ok()?;
        let moov = read_moov(&mut f)?;
        if let Some(c) = chpl(&moov) {
            if c.len() > 1 { return Some(c); }
        }
        quicktime(&mut f, &moov)
    })()
    .unwrap_or_default();
    // Chapter math (durations, "next chapter") assumes ascending start times.
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    v
}
