use super::{
    change_child, child, chunk_offsets, invalid, next_atom, offset_width, read_offset, rewrite,
    table, u32_at, write_atom, FileAtom, Kind, LFE_SILENCE, REPLACED_PACKETS,
};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
};

fn track_index(mut movie: &[u8], kind: Kind) -> io::Result<&[u8]> {
    while !movie.is_empty() {
        let track = next_atom(&mut movie)?;
        if track.kind == *b"trak" {
            let media = child(track.body, *b"mdia")?;
            if child(media, *b"hdlr")?.get(8..12) == Some(&kind) {
                return child(child(media, *b"minf")?, *b"stbl");
            }
        }
    }
    Err(invalid("MP4 track is missing"))
}

fn find_patch(file: &mut File) -> io::Result<bool> {
    const MAX_INDEX_BYTES: u64 = 64 * 1024 * 1024;
    let tail_len = u64::from(REPLACED_PACKETS) * LFE_SILENCE.len() as u64;
    let end = file.metadata()?.len();
    let mut cursor = 0;
    let mut movie = None;
    let mut tail = None;
    let mut saw_media = false;

    while cursor < end {
        let atom = FileAtom::read(file, cursor, end)?;
        cursor = atom.end;
        match &atom.kind {
            b"moov" => movie = Some(atom),
            b"mdat" => {
                if saw_media && atom.end - atom.body == tail_len {
                    let bytes = atom.payload(file, tail_len)?;
                    if bytes
                        .as_chunks::<{ LFE_SILENCE.len() }>()
                        .0
                        .iter()
                        .all(|packet| *packet == LFE_SILENCE)
                    {
                        tail = Some(atom.body);
                    }
                }
                saw_media = true;
            }
            _ => {}
        }
    }

    let (Some(movie), Some(tail)) = (movie, tail) else {
        return Ok(false);
    };
    let movie = movie.payload(file, MAX_INDEX_BYTES)?;
    let audio = track_index(&movie, *b"soun")?;
    let (kind, offsets) = chunk_offsets(audio)?;
    let width = offset_width(kind);
    let offsets = table(offsets, width)?;
    let chunks = offsets.len() as u32;
    let last_offset = offsets.last().map(read_offset);
    let last_run = table(child(audio, *b"stsc")?, 12)?.last();

    let sizes = child(audio, *b"stsz")?;
    let count = u32_at(sizes, 8)?;
    if last_offset != Some(tail) || count <= REPLACED_PACKETS {
        return Ok(false);
    }
    let Some(run) = last_run else {
        return Ok(false);
    };
    let first_chunk = u32_at(run, 0)?;
    if first_chunk == 0
        || first_chunk > chunks
        || u32_at(run, 4)? != REPLACED_PACKETS
        || u32_at(run, 8)? != 1
    {
        return Ok(false);
    }
    let fixed_size = u32_at(sizes, 4)?;
    if fixed_size != 0 {
        return Ok(fixed_size == LFE_SILENCE.len() as u32);
    }
    let (samples, extra) = sizes[12..].as_chunks::<4>();
    Ok(extra.is_empty()
        && samples.len() == count as usize
        && samples
            .iter()
            .rev()
            .take(REPLACED_PACKETS as usize)
            .all(|size| u32::from_be_bytes(*size) == LFE_SILENCE.len() as u32))
}

pub(crate) fn is_patched(path: &Path) -> bool {
    File::open(path)
        .and_then(|mut file| find_patch(&mut file))
        .unwrap_or(false)
}

fn shift_chunk_offsets(index: &[u8], data_start: u64, shift: u64) -> io::Result<Vec<u8>> {
    change_child(index, *b"trak", |track| {
        change_child(track, *b"mdia", |media| {
            change_child(media, *b"minf", |info| {
                change_child(info, *b"stbl", |samples| {
                    rewrite(samples, |atom, out| {
                        if !matches!(&atom.kind, b"stco" | b"co64") {
                            out.extend_from_slice(atom.bytes);
                            return Ok(());
                        }
                        let offsets: Vec<u64> = table(atom.body, offset_width(atom.kind))?
                            .map(|row| {
                                let offset = read_offset(row);
                                if offset < data_start {
                                    return Err(invalid("MP4 chunk precedes media data"));
                                }
                                offset
                                    .checked_add(shift)
                                    .ok_or_else(|| invalid("MP4 chunk offset overflow"))
                            })
                            .collect::<io::Result<_>>()?;
                        let wide = atom.kind == *b"co64"
                            || offsets.iter().any(|&offset| u32::try_from(offset).is_err());
                        let mut body = atom.body[..8].to_vec();
                        for offset in offsets {
                            if wide {
                                body.extend_from_slice(&offset.to_be_bytes());
                            } else {
                                body.extend_from_slice(&(offset as u32).to_be_bytes());
                            }
                        }
                        write_atom(out, if wide { *b"co64" } else { *b"stco" }, &body)
                    })
                })
            })
        })
    })
}

pub(super) fn shift_media(file: &mut File, start: u64, end: u64, shift: u64) -> io::Result<()> {
    if shift == 0 {
        return Ok(());
    }
    let new_end = end
        .checked_add(shift)
        .ok_or_else(|| invalid("MP4 size overflow"))?;
    file.set_len(new_end)?;
    let mut buffer = vec![0; 1024 * 1024];
    let mut cursor = end;
    // copy backwards so moving bytes forward can't overwrite unread media
    while cursor > start {
        let count = (cursor - start).min(buffer.len() as u64) as usize;
        cursor -= count as u64;
        file.seek(SeekFrom::Start(cursor))?;
        file.read_exact(&mut buffer[..count])?;
        file.seek(SeekFrom::Start(cursor + shift))?;
        file.write_all(&buffer[..count])?;
    }
    Ok(())
}

pub(super) fn place_index(
    index: Vec<u8>,
    start: u64,
    data_start: u64,
) -> io::Result<(Vec<u8>, u64)> {
    let room = data_start - start;
    let mut shift = 0;
    let mut adjusted = None;
    loop {
        let len = adjusted.as_ref().unwrap_or(&index).len() as u64 + 8;
        if len <= room + shift && matches!(room + shift - len, 0 | 8..) {
            return Ok((adjusted.unwrap_or(index), shift));
        }
        // a wider chunk table can grow the index again past 4 gib
        // widths only ever increase, so each pass either fits or promotes the table
        shift = len + 8 - room.min(len + 8);
        adjusted = Some(shift_chunk_offsets(&index, data_start, shift)?);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growing_front_index_rechecks_offsets_after_promoting_to_co64() {
        let wrap = |kind, body: &[u8]| {
            let mut bytes = Vec::new();
            write_atom(&mut bytes, kind, body).unwrap();
            bytes
        };
        let offset = u32::MAX - 5;
        let mut chunks = [0; 4].to_vec();
        chunks.extend_from_slice(&1u32.to_be_bytes());
        chunks.extend_from_slice(&offset.to_be_bytes());
        let index = [*b"stco", *b"stbl", *b"minf", *b"mdia", *b"trak"]
            .into_iter()
            .fold(chunks, |body, kind| wrap(kind, &body));

        let start = 32;
        let room = (index.len() + 4) as u64;
        let data_start = start + room;
        let (adjusted, shift) = place_index(index, start, data_start).unwrap();
        assert_eq!(shift, 16);

        let mut sample_table = &adjusted[..];
        for kind in [*b"trak", *b"mdia", *b"minf", *b"stbl"] {
            sample_table = child(sample_table, kind).unwrap();
        }
        let (kind, offsets) = chunk_offsets(sample_table).unwrap();
        assert_eq!(kind, *b"co64");
        let stored = table(offsets, 8).unwrap().next().unwrap();
        assert_eq!(read_offset(stored), u64::from(offset) + shift);
        assert_eq!(adjusted.len() as u64 + 16, room + shift);
    }
}
