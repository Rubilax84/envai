//! Single-disk ZIP. Check directory and local headers before decoding each
//! stored or deflated member. Never allocate from an unchecked length.
use super::{
    members::{COUNT, RATIO, TOTAL},
    read,
};
use flate2::{Crc, Decompress, FlushDecompress, Status};

fn short(data: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn long(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize)
}

pub fn visit(data: &[u8], mut member: impl FnMut(&str, &[u8]) -> Option<()>) -> Option<()> {
    let end = data.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let record = &data[end..];
    let count = short(record, 10)?;
    let start = long(record, 16)?;
    if count > COUNT
        || long(record, 4)? != 0
        || short(record, 8)? != count
        || start.checked_add(long(record, 12)?)? != end
        || record.len() != 22 + short(record, 20)?
    {
        return None;
    }
    let mut directory = &data[start..end];
    let mut remaining = TOTAL;
    let mut offset = 0;
    for _ in 0..count {
        let header = directory;
        let flags = short(header, 8)?;
        let method = short(header, 10)?;
        let packed = long(header, 20)?;
        let size = long(header, 24)?;
        let len = short(header, 28)?;
        if !header.starts_with(b"PK\x01\x02")
            || flags & !0x80e != 0
            || short(header, 34)? != 0
            || size > read::LARGEST as usize
            || size > packed.saturating_mul(RATIO)
            || len == 0
            || len > 1024
            || long(header, 42)? != offset
        {
            return None;
        }
        remaining = remaining.checked_sub(size)?;
        let name = header.get(46..46 + len)?;
        directory = header.get(46 + len + short(header, 30)? + short(header, 32)?..)?;
        let local = data.get(offset..start)?;
        if !local.starts_with(b"PK\x03\x04")
            || short(local, 6)? != flags
            || short(local, 8)? != method
            || short(local, 26)? != len
            || local.get(30..30 + len)? != name
        {
            return None;
        }
        let from = 30 + len + short(local, 28)?;
        let to = from.checked_add(packed)?;
        let input = local.get(from..to)?;
        offset += to;
        let sizes = if flags & 8 == 0 {
            local.get(14..26)?
        } else {
            let prefix = if local[to..].starts_with(b"PK\x07\x08") {
                4
            } else {
                0
            };
            offset += prefix + 12;
            local.get(to + prefix..to + prefix + 12)?
        };
        if sizes != header.get(16..28)? {
            return None;
        }
        let mut plain = Vec::new();
        let bytes = match method {
            0 if packed == size => input,
            8 => {
                plain.resize(size + 1, 0);
                let mut decoder = Decompress::new(false);
                if decoder
                    .decompress(input, &mut plain, FlushDecompress::Finish)
                    .ok()?
                    != Status::StreamEnd
                    || decoder.total_in() != packed as u64
                    || decoder.total_out() != size as u64
                {
                    return None;
                }
                &plain[..size]
            }
            _ => return None,
        };
        let mut crc = Crc::new();
        crc.update(bytes);
        if crc.sum() as usize != long(header, 16)? {
            return None;
        }
        let name = std::str::from_utf8(name).ok()?;
        if !name.ends_with('/') || !bytes.is_empty() {
            member(name, bytes)?
        }
    }
    (directory.is_empty() && offset == start).then_some(())
}
