//! Length-delimited payloads on the authenticated SSH data stream. Object
//! boundaries and the SSH reader's buffer size are independent of packet size.
use std::io::{self, Read, Write};

pub(crate) struct PacketWriter<'a, W> {
    stream: &'a mut W,
    maximum: u64,
}

impl<'a, W: Write> PacketWriter<'a, W> {
    pub(crate) fn new(stream: &'a mut W, maximum: u64) -> Self {
        Self { stream, maximum }
    }
}

impl<W: Write> Write for PacketWriter<'_, W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }
        let length = self.maximum.min(data.len() as u64);
        if length == 0 {
            return Err(io::Error::other("zero packet limit"));
        }
        self.stream.write_all(&length.to_be_bytes())?;
        self.stream.write_all(&data[..length as usize])?;
        Ok(length as usize)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

pub(crate) struct PacketReader<'a, R> {
    stream: &'a mut R,
    maximum: u64,
    remaining: u64,
    total: u64,
}

impl<'a, R: Read> PacketReader<'a, R> {
    pub(crate) fn new(stream: &'a mut R, maximum: u64, total: u64) -> Self {
        Self {
            stream,
            maximum,
            remaining: 0,
            total,
        }
    }
}

impl<R: Read> Read for PacketReader<'_, R> {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        if data.is_empty() || self.total == 0 {
            return Ok(0);
        }
        if self.remaining == 0 {
            let mut size = [0; 8];
            self.stream.read_exact(&mut size)?;
            self.remaining = u64::from_be_bytes(size);
            if self.remaining == 0 || self.remaining > self.maximum || self.remaining > self.total {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid source packet length",
                ));
            }
        }
        let size = self.remaining.min(data.len() as u64) as usize;
        let got = self.stream.read(&mut data[..size])?;
        if got == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.total -= got as u64;
        self.remaining -= got as u64;
        Ok(got)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn payload_larger_than_one_packet_crosses_arbitrary_read_boundaries() {
        let data = b"one object several packets";
        let mut wire = Vec::new();
        PacketWriter::new(&mut wire, 5).write_all(data).unwrap();
        let mut lengths = vec![];
        let mut pos = 0;
        while pos < wire.len() {
            let n = u64::from_be_bytes(wire[pos..pos + 8].try_into().unwrap());
            lengths.push(n);
            pos += 8 + n as usize;
        }
        assert_eq!(lengths, [5, 5, 5, 5, 5, 1]);
        let mut slice = wire.as_slice();
        let mut reader = PacketReader::new(&mut slice, 5, data.len() as u64);
        let mut restored = vec![0; data.len()];
        for part in restored.chunks_mut(3) {
            reader.read_exact(part).unwrap();
        }
        assert_eq!(restored, data);
        assert!(slice.is_empty());
    }
}
