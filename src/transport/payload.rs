//! SHA-256 and publication use the same bytes from each read of a payload.
use std::io::{self, Read, Write};

use sha2::{Digest, Sha256};

pub(crate) const BUFFER_BYTES: usize = 64 * 1024;

pub(crate) fn copy_hashed(
    input: &mut impl Read,
    output: &mut impl Write,
    mut advanced: impl FnMut(u64),
) -> io::Result<(u64, String)> {
    let mut sha = Sha256::new();
    let mut length = 0;
    let mut buffer = [0; BUFFER_BYTES];
    loop {
        let n = match input.read(&mut buffer) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        #[cfg(test)]
        observation::read(n);
        if n == 0 {
            break;
        }
        let bytes = &buffer[..n];
        output.write_all(bytes)?;
        sha.update(bytes);
        #[cfg(test)]
        observation::hashed(bytes.len());
        length += n as u64;
        advanced(n as u64);
    }
    let digest = format!("{:x}", sha.finalize());
    #[cfg(test)]
    observation::finished();
    Ok((length, digest))
}

pub(crate) fn stored_digest(input: &mut impl Read) -> io::Result<String> {
    let check = || copy_hashed(input, &mut io::sink(), |_| {});
    #[cfg(test)]
    let (_, hash) = observation::stored(check)?;
    #[cfg(not(test))]
    let (_, hash) = {
        let mut check = check;
        check()
    }?;
    Ok(hash)
}

/// Observe real reads and RustCrypto updates on just the selected endpoint thread.
#[cfg(test)]
pub(crate) mod observation {
    use std::cell::Cell;
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub(crate) struct Counts {
        pub read: usize,
        pub hashed: usize,
        pub passes: usize,
        pub stored_read: usize,
        pub stored_hashed: usize,
        pub stored_passes: usize,
    }

    thread_local! { static COUNTS: Cell<Counts> = const { Cell::new(Counts { read: 0, hashed: 0, passes: 0, stored_read: 0, stored_hashed: 0, stored_passes: 0 }) }; }

    pub(super) fn read(n: usize) {
        COUNTS.set(Counts {
            read: COUNTS.get().read + n,
            ..COUNTS.get()
        });
    }

    pub(super) fn hashed(n: usize) {
        COUNTS.set(Counts {
            hashed: COUNTS.get().hashed + n,
            ..COUNTS.get()
        });
    }

    pub(super) fn finished() {
        COUNTS.set(Counts {
            passes: COUNTS.get().passes + 1,
            ..COUNTS.get()
        });
    }

    pub(super) fn stored<T>(op: impl FnOnce() -> T) -> T {
        let (result, observed) = measure(op);
        let mut counts = COUNTS.get();
        counts.stored_read += observed.read;
        counts.stored_hashed += observed.hashed;
        counts.stored_passes += observed.passes;
        COUNTS.set(counts);
        result
    }

    pub(crate) fn measure<T>(op: impl FnOnce() -> T) -> (T, Counts) {
        let previous = COUNTS.replace(Counts::default());
        let result = op();
        (result, COUNTS.replace(previous))
    }
}
