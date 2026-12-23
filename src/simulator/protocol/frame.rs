//! Read newline-delimited runner output under a byte limit.
use super::super::{BufRead, BufReader, MAX_LINE_BYTES, io};

pub(super) enum LineFrame {
    Complete(String),
    Discarded,
}

/// Consume one frame at a time without allocating in proportion to untrusted lengths.
pub(super) struct FrameReader<R>(BufReader<R>);

impl<R: io::Read> FrameReader<R> {
    pub(super) fn new(source: R) -> Self { Self(BufReader::new(source)) }
    pub(super) fn next_frame(&mut self) -> io::Result<Option<LineFrame>> {
        let reader = &mut self.0;
        let mut bytes = Vec::new();
        // Read one extra byte to distinguish a complete frame at the limit
        // from an oversized frame. Discard the remainder without buffering it.
        let limit = u64::try_from(MAX_LINE_BYTES + 1).map_err(io::Error::other)?;
        let count = io::Read::take(&mut *reader, limit).read_until(b'\n', &mut bytes)?;
        if count == 0 {
            return Ok(None);
        }
        if bytes.last() != Some(&b'\n') {
            reader.skip_until(b'\n')?;
            return Ok(Some(LineFrame::Discarded));
        }
        if count > MAX_LINE_BYTES {
            return Ok(Some(LineFrame::Discarded));
        }
        Ok(Some(
            String::from_utf8(bytes).map_or(LineFrame::Discarded, LineFrame::Complete),
        ))
    }
}
