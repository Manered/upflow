use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
};

const REPLACED_PACKETS: u32 = 4;
// the orion sample's aac-lc program config signals two lfe elements at 48 khz
const LFE_SILENCE: [u8; 15] = [
    0xa0, 0x98, 0x00, 0x40, 0x01, 0x28, 0x00, 0x64, 0x00, 0x00, 0x03, 0x50, 0x00, 0x00, 0x38,
];

type Kind = [u8; 4];

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

fn u32_at(bytes: &[u8], offset: usize) -> io::Result<u32> {
    let field = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| invalid("Truncated MP4 table"))?;
    Ok(u32::from_be_bytes(field.try_into().unwrap()))
}

struct Atom<'a> {
    kind: Kind,
    bytes: &'a [u8],
    body: &'a [u8],
}

fn next_atom<'a>(remaining: &mut &'a [u8]) -> io::Result<Atom<'a>> {
    let size = u32_at(remaining, 0)?;
    let kind = remaining
        .get(4..8)
        .ok_or_else(|| invalid("Truncated MP4 box"))?
        .try_into()
        .unwrap();
    let (size, header) = match size {
        0 => (remaining.len(), 8),
        1 => {
            let extended = remaining
                .get(8..16)
                .ok_or_else(|| invalid("Truncated MP4 box"))?;
            let size = u64::from_be_bytes(extended.try_into().unwrap());
            (
                usize::try_from(size).map_err(|_| invalid("MP4 box too large"))?,
                16,
            )
        }
        size => (size as usize, 8),
    };
    if size < header || size > remaining.len() {
        return Err(invalid("Invalid MP4 box size"));
    }
    let (bytes, rest) = remaining.split_at(size);
    *remaining = rest;
    Ok(Atom {
        kind,
        bytes,
        body: &bytes[header..],
    })
}

fn child(mut body: &[u8], kind: Kind) -> io::Result<&[u8]> {
    while !body.is_empty() {
        let atom = next_atom(&mut body)?;
        if atom.kind == kind {
            return Ok(atom.body);
        }
    }
    Err(invalid("Missing MP4 box"))
}

fn write_atom(out: &mut Vec<u8>, kind: Kind, body: &[u8]) -> io::Result<()> {
    let size = u32::try_from(body.len() + 8).map_err(|_| invalid("MP4 index too large"))?;
    out.extend_from_slice(&size.to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    Ok(())
}

fn rewrite(
    mut body: &[u8],
    mut update: impl FnMut(Atom<'_>, &mut Vec<u8>) -> io::Result<()>,
) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(body.len());
    while !body.is_empty() {
        update(next_atom(&mut body)?, &mut out)?;
    }
    Ok(out)
}

fn change_child(
    body: &[u8],
    kind: Kind,
    mut change: impl FnMut(&[u8]) -> io::Result<Vec<u8>>,
) -> io::Result<Vec<u8>> {
    rewrite(body, |atom, out| {
        if atom.kind == kind {
            write_atom(out, kind, &change(atom.body)?)
        } else {
            out.extend_from_slice(atom.bytes);
            Ok(())
        }
    })
}

fn table(body: &[u8], row_size: usize) -> io::Result<std::slice::ChunksExact<'_, u8>> {
    let count = u32_at(body, 4)? as usize;
    let rows = body
        .get(8..)
        .ok_or_else(|| invalid("Truncated MP4 table"))?
        .chunks_exact(row_size);
    if rows.len() != count || !rows.remainder().is_empty() {
        return Err(invalid("Invalid MP4 table count"));
    }
    Ok(rows)
}

struct FileAtom {
    kind: Kind,
    body: u64,
    end: u64,
}

impl FileAtom {
    fn read(file: &mut File, start: u64, end_of_file: u64) -> io::Result<Self> {
        file.seek(SeekFrom::Start(start))?;
        let mut header = [0; 8];
        file.read_exact(&mut header)?;
        let (size, header_size) = match u32_at(&header, 0)? {
            0 => (end_of_file - start, 8),
            1 => {
                let mut extended = [0; 8];
                file.read_exact(&mut extended)?;
                (u64::from_be_bytes(extended), 16)
            }
            size => (u64::from(size), 8),
        };
        if size < header_size || size > end_of_file - start {
            return Err(invalid("Invalid MP4 box length"));
        }
        Ok(Self {
            kind: header[4..].try_into().unwrap(),
            body: start + header_size,
            end: start + size,
        })
    }

    fn payload(&self, file: &mut File, limit: u64) -> io::Result<Vec<u8>> {
        let len = self.end - self.body;
        if len > limit {
            return Err(invalid("MP4 index too large"));
        }
        let len = usize::try_from(len).map_err(|_| invalid("MP4 index too large"))?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(len).map_err(io::Error::other)?;
        bytes.resize(len, 0);
        file.seek(SeekFrom::Start(self.body))?;
        file.read_exact(&mut bytes)?;
        Ok(bytes)
    }
}

fn chunk_offsets(samples: &[u8]) -> io::Result<(Kind, &[u8])> {
    if let Ok(offsets) = child(samples, *b"co64") {
        Ok((*b"co64", offsets))
    } else {
        child(samples, *b"stco").map(|offsets| (*b"stco", offsets))
    }
}

fn offset_width(kind: Kind) -> usize {
    if kind == *b"co64" {
        8
    } else {
        4
    }
}

fn read_offset(bytes: &[u8]) -> u64 {
    match bytes.len() {
        4 => u64::from(u32::from_be_bytes(bytes.try_into().unwrap())),
        8 => u64::from_be_bytes(bytes.try_into().unwrap()),
        _ => unreachable!("chunk offsets are four or eight bytes"),
    }
}

mod index;
mod patch;

pub(crate) use index::is_patched;
pub(crate) use patch::patch_audio_tail;
