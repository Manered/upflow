use super::{
    change_child, child, chunk_offsets, invalid, offset_width, read_offset, rewrite, table,
    u32_at, write_atom, FileAtom, LFE_SILENCE, REPLACED_PACKETS,
};
use super::index::{place_index, shift_media};
use std::{
    fs::OpenOptions,
    io::{self, Seek, SeekFrom, Write},
    path::Path,
};

fn patch_samples(stbl: &[u8], tail_offset: u64) -> io::Result<Option<Vec<u8>>> {
    let stsz = child(stbl, *b"stsz")?;
    let size = u32_at(stsz, 4)?;
    let samples = u32_at(stsz, 8)?;
    if samples <= REPLACED_PACKETS {
        return Ok(None);
    }
    let keep = samples - REPLACED_PACKETS;
    let mut sizes = stsz[..4].to_vec();
    sizes.extend_from_slice(&[0; 4]);
    sizes.extend_from_slice(&samples.to_be_bytes());
    if size == 0 {
        let (original, trailing) = stsz[12..].as_chunks::<4>();
        if original.len() != samples as usize || !trailing.is_empty() {
            return Err(invalid("Invalid MP4 sample sizes"));
        }
        sizes.extend_from_slice(&stsz[12..12 + keep as usize * 4]);
    } else {
        for _ in 0..keep {
            sizes.extend_from_slice(&size.to_be_bytes());
        }
    }
    for _ in 0..REPLACED_PACKETS {
        sizes.extend_from_slice(&(LFE_SILENCE.len() as u32).to_be_bytes());
    }

    let original_runs = child(stbl, *b"stsc")?;
    let mut runs = table(original_runs, 12)?.peekable();
    let mut per_chunk = 0;
    let mut sample_index = 0u32;
    let (offset_kind, offsets) = chunk_offsets(stbl)?;
    let wide = offset_kind == *b"co64";
    let mut new_offsets = Vec::new();
    let mut new_runs = Vec::new();
    for (index, row) in table(offsets, offset_width(offset_kind))?.enumerate() {
        let chunk = index as u32 + 1;
        if let Some(next) = runs.peek() {
            let start = u32_at(next, 0)?;
            if start < chunk {
                return Err(invalid("Invalid MP4 chunk order"));
            }
            if start == chunk {
                per_chunk = u32_at(next, 4)?;
                if u32_at(next, 8)? != 1 {
                    return Err(invalid("Unexpected AAC sample description"));
                }
                runs.next();
            }
        }
        if per_chunk == 0 {
            return Err(invalid("MP4 chunk has no samples"));
        }
        if sample_index < keep {
            let count = per_chunk.min(keep - sample_index);
            if new_runs.last().is_none_or(|&(_, prior)| prior != count) {
                new_runs.push((chunk, count));
            }
            new_offsets.push(read_offset(row));
        }
        sample_index = sample_index
            .checked_add(per_chunk)
            .ok_or_else(|| invalid("MP4 sample count overflow"))?;
    }
    if sample_index != samples || runs.next().is_some() {
        return Err(invalid("MP4 chunks do not cover all audio samples"));
    }
    let tail_chunk = new_offsets.len() as u32 + 1;
    if new_runs
        .last()
        .is_none_or(|&(_, prior)| prior != REPLACED_PACKETS)
    {
        new_runs.push((tail_chunk, REPLACED_PACKETS));
    }
    new_offsets.push(tail_offset);

    let mut chunk_runs = original_runs[..4].to_vec();
    chunk_runs.extend_from_slice(&(new_runs.len() as u32).to_be_bytes());
    for (chunk, count) in new_runs {
        chunk_runs.extend_from_slice(&chunk.to_be_bytes());
        chunk_runs.extend_from_slice(&count.to_be_bytes());
        chunk_runs.extend_from_slice(&1u32.to_be_bytes());
    }
    let wide = wide || tail_offset > u64::from(u32::MAX);
    let mut chunk_offsets = offsets[..4].to_vec();
    chunk_offsets.extend_from_slice(&(new_offsets.len() as u32).to_be_bytes());
    for offset in new_offsets {
        if wide {
            chunk_offsets.extend_from_slice(&offset.to_be_bytes());
        } else {
            chunk_offsets.extend_from_slice(&(offset as u32).to_be_bytes());
        }
    }
    rewrite(stbl, |atom, out| match &atom.kind {
        b"stsz" => write_atom(out, atom.kind, &sizes),
        b"stsc" => write_atom(out, atom.kind, &chunk_runs),
        b"co64" | b"stco" => {
            write_atom(out, if wide { *b"co64" } else { *b"stco" }, &chunk_offsets)
        }
        _ => {
            out.extend_from_slice(atom.bytes);
            Ok(())
        }
    })
    .map(Some)
}

fn video_encoder_tag() -> io::Result<Vec<u8>> {
    let mut data = vec![0, 0, 0, 1, 0, 0, 0, 0];
    data.extend_from_slice(concat!("upflow ", env!("CARGO_PKG_VERSION"), "\0").as_bytes());
    let mut name = Vec::new();
    write_atom(&mut name, *b"data", &data)?;
    let mut tags = Vec::new();
    write_atom(&mut tags, *b"\xa9too", &name)?;
    let mut meta = vec![0; 4];
    let mut handler = [0; 25];
    handler[8..12].copy_from_slice(b"mdir");
    write_atom(&mut meta, *b"hdlr", &handler)?;
    write_atom(&mut meta, *b"ilst", &tags)?;
    let mut udta = Vec::new();
    write_atom(&mut udta, *b"meta", &meta)?;
    Ok(udta)
}

fn without_global_encoder(udta: &[u8]) -> io::Result<Vec<u8>> {
    rewrite(udta, |atom, out| {
        if atom.kind != *b"meta" {
            out.extend_from_slice(atom.bytes);
            return Ok(());
        }
        let mut meta = atom
            .body
            .get(..4)
            .ok_or_else(|| invalid("Invalid MP4 metadata"))?
            .to_vec();
        let mut has_metadata = false;
        let entries = rewrite(&atom.body[4..], |entry, out| {
            if entry.kind == *b"ilst" {
                let list = rewrite(entry.body, |tag, out| {
                    if tag.kind != *b"\xa9too" {
                        out.extend_from_slice(tag.bytes);
                    }
                    Ok(())
                })?;
                if !list.is_empty() {
                    has_metadata = true;
                    write_atom(out, entry.kind, &list)?;
                }
            } else {
                has_metadata |= entry.kind != *b"hdlr";
                out.extend_from_slice(entry.bytes);
            }
            Ok(())
        })?;
        if has_metadata {
            meta.extend_from_slice(&entries);
            write_atom(out, atom.kind, &meta)?;
        }
        Ok(())
    })
}

fn patch_index(moov: &[u8], tail_offset: u64) -> io::Result<Option<Vec<u8>>> {
    let mut patched_audio = false;
    let index = rewrite(moov, |atom, out| {
        match &atom.kind {
            b"trak" => {
                let mdia = child(atom.body, *b"mdia")?;
                match child(mdia, *b"hdlr")?.get(8..12) {
                    Some(b"soun") => {
                        let stbl = child(child(mdia, *b"minf")?, *b"stbl")?;
                        if let Some(index) = patch_samples(stbl, tail_offset)? {
                            let track = change_child(atom.body, *b"mdia", |mdia| {
                                let mdia = change_child(mdia, *b"hdlr", |body| {
                                    let mut handler = body
                                        .get(..24)
                                        .ok_or_else(|| invalid("Invalid audio handler"))?
                                        .to_vec();
                                    handler.extend_from_slice(b"SoundHandler\0");
                                    Ok(handler)
                                })?;
                                change_child(&mdia, *b"minf", |minf| {
                                    change_child(minf, *b"stbl", |_| Ok(index.clone()))
                                })
                            })?;
                            patched_audio = true;
                            return write_atom(out, atom.kind, &track);
                        }
                    }
                    Some(b"vide") => {
                        let mut track = atom.body.to_vec();
                        write_atom(&mut track, *b"udta", &video_encoder_tag()?)?;
                        return write_atom(out, atom.kind, &track);
                    }
                    _ => {}
                }
            }
            b"udta" => {
                let metadata = without_global_encoder(atom.body)?;
                if !metadata.is_empty() {
                    write_atom(out, atom.kind, &metadata)?;
                }
                return Ok(());
            }
            _ => {}
        }
        out.extend_from_slice(atom.bytes);
        Ok(())
    })?;
    Ok(patched_audio.then_some(index))
}

pub(crate) fn patch_audio_tail(path: &Path) -> io::Result<bool> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let file_size = file.metadata()?.len();
    let mut start = 0;
    while start < file_size {
        let atom = FileAtom::read(&mut file, start, file_size)?;
        if atom.kind == *b"moov" {
            let original = atom.payload(&mut file, u64::MAX)?;
            let Some(index) = patch_index(&original, file_size + 8)? else {
                return Ok(false);
            };
            let mut data_start = atom.end;
            while data_start < file_size {
                let next = FileAtom::read(&mut file, data_start, file_size)?;
                if next.kind != *b"free" {
                    break;
                }
                data_start = next.end;
            }

            let (index, shift) = place_index(index, start, data_start)?;
            let mut top = Vec::new();
            write_atom(&mut top, *b"moov", &index)?;
            let padding = usize::try_from(data_start + shift - start - top.len() as u64)
                .map_err(|_| invalid("MP4 index padding too large"))?;
            if padding != 0 {
                write_atom(&mut top, *b"free", &vec![0; padding - 8])?;
            }
            let mut tail = Vec::new();
            write_atom(
                &mut tail,
                *b"mdat",
                &LFE_SILENCE.repeat(REPLACED_PACKETS as usize),
            )?;

            shift_media(&mut file, data_start, file_size, shift)?;
            file.seek(SeekFrom::Start(start))?;
            file.write_all(&top)?;
            file.seek(SeekFrom::End(0))?;
            file.write_all(&tail)?;
            return Ok(true);
        }
        if atom.kind == *b"mdat" {
            break;
        }
        start = atom.end;
    }
    Err(invalid("MP4 faststart index is missing"))
}

