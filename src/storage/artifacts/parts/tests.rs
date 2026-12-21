use super::*;
use crate::domain::digest;
use std::io::Seek;
use std::os::unix::fs::FileExt;

const WIRE: Wire<'static> = Wire {
    maximum: 3,
    stream: None,
};

fn object(bytes: &[u8]) -> Artifact {
    Artifact {
        sha256: digest(bytes),
        length: bytes.len() as u64,
    }
}
fn requests(ranges: &[(u64, u64)]) -> Vec<u8> {
    let mut list = Vec::new();
    for &(offset, length) in ranges {
        protocol::write(&mut list, &Request::ReadPart { offset, length }).unwrap();
    }
    protocol::write(&mut list, &Request::PartsComplete).unwrap();
    list
}
fn wire_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(bytes).unwrap();
    file.rewind().unwrap();
    let mut raw = Vec::new();
    let size = bytes.len() as u64;
    assert_eq!(
        WIRE.send(
            &object(bytes),
            &mut file,
            &mut requests(&[(0, size)]).as_slice(),
            &mut raw
        )
        .unwrap(),
        size
    );
    raw
}

#[test]
fn sending_is_limited_to_valid_forward_ranges_of_the_selected_member() {
    let mut file = tempfile::tempfile().unwrap();
    let base = 37;
    let offset = (1u64 << 32) + PART;
    let mut large = object(b"end");
    large.length += offset;
    file.write_all_at(b"endNEXT", base + offset).unwrap();
    for (pos, len) in [
        (1, PART),
        (u64::MAX, PART),
        (0, 0),
        (offset, 4),
        (offset, 2),
        (offset + PART, PART),
    ] {
        let mut output = Vec::new();
        file.seek(SeekFrom::Start(base)).unwrap();
        assert!(
            WIRE.send(
                &large,
                &mut file,
                &mut requests(&[(pos, len)]).as_slice(),
                &mut output
            )
            .is_err()
        );
        assert!(output.is_empty());
    }
    for again in [true, false] {
        let mut ranges = vec![(offset, 3)];
        if again {
            ranges.push((offset, 3));
        }
        file.seek(SeekFrom::Start(base)).unwrap();
        let mut output = Vec::new();
        let sent = WIRE.send(
            &large,
            &mut file,
            &mut requests(&ranges).as_slice(),
            &mut output,
        );
        if again {
            assert!(sent.is_err());
        } else {
            assert_eq!(sent.unwrap(), 3);
        }
        let mut wire = output.as_slice();
        let mut tail = Vec::new();
        PacketReader::new(&mut wire, 3, 3)
            .read_to_end(&mut tail)
            .unwrap();
        assert_eq!(tail, b"end");
        let seal: Seal = control(&mut wire).unwrap();
        assert_eq!(
            (seal.offset, seal.length, seal.sha256),
            (offset, 3, digest(b"end"))
        );
        assert!(wire.is_empty());
    }
}

#[test]
fn short_payload_changed_part_and_wrong_total_cannot_publish() {
    let dir = tempfile::tempdir().unwrap();
    let objects = Objects::open(dir.path()).unwrap();
    let bytes = b"payload";
    let good = wire_bytes(bytes);
    let mut damaged = good.clone();
    damaged[8] ^= 1;
    let expected = object(bytes);
    for mut input in [
        &good[..9],
        &good[..good.len() - 1],
        &damaged,
        &wire_bytes(b"altered"),
    ] {
        let mut receipt = Vec::new();
        assert!(
            objects
                .receive_parts(&expected, &WIRE, &mut input, &mut receipt, None)
                .is_err()
        );
        assert!(!objects.path(&expected.sha256).unwrap().exists());
        let request: Request = control(&mut receipt.as_slice()).unwrap();
        assert!(matches!(
            request,
            Request::ReadPart {
                offset: 0,
                length: 7
            }
        ));
        assert!(!String::from_utf8_lossy(&receipt).contains("parts_complete"));
    }
    let mut receipt = Vec::new();
    assert_eq!(
        objects
            .receive_parts(&expected, &WIRE, &mut good.as_slice(), &mut receipt, None)
            .unwrap(),
        7
    );
    assert_eq!(receipt, requests(&[(0, 7)]));
    let mut next = Vec::new();
    assert_eq!(
        objects
            .receive_parts(&expected, &WIRE, &mut io::empty(), &mut next, None)
            .unwrap(),
        0
    );
    assert_eq!(next, requests(&[]));
    assert_eq!(
        fs::read(objects.path(&expected.sha256).unwrap()).unwrap(),
        bytes
    );
    assert_eq!(
        fs::read_dir(dir.path().join("objects/.incoming"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn failed_source_does_not_send_a_seal_for_the_incorrect_content() {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(b"changed").unwrap();
    for size in [3, 7] {
        file.set_len(size).unwrap();
        if size == 7 {
            file.write_all_at(b"changed", 0).unwrap();
        }
        file.rewind().unwrap();
        let mut out = Vec::new();
        assert!(
            WIRE.send(
                &object(b"payload"),
                &mut file,
                &mut requests(&[(0, 7)]).as_slice(),
                &mut out
            )
            .is_err()
        );
        assert!(!out.contains(&b'{'));
    }
}
