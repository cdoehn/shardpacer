"""Known independent tests for workload contrasts; each test checks its work."""
import hashlib
import os
from pathlib import Path
import zlib

import pytest
import imports_fixture


@pytest.mark.parametrize("i", range(24))
def test_short(i):
    assert imports_fixture.value(i) == i + 143


@pytest.mark.parametrize("i", range(12))
def test_cpu(i):
    payload = (bytes([i + 1]) * 4096) * 64
    result = hashlib.pbkdf2_hmac("sha256", payload[:64], bytes([i]), 55000 + (i % 4) * 30000)
    assert len(result) == 32 and any(result)


@pytest.mark.parametrize("i", range(12))
def test_files(i, tmp_path):
    payload = bytes([i + 1]) * 2048
    for j in range(160):
        (tmp_path / str(j)).write_bytes(payload)
    assert sum(p.stat().st_size for p in tmp_path.iterdir()) == 160 * len(payload)
    assert (tmp_path / "17").read_bytes() == payload


@pytest.mark.parametrize("i", range(6))
def test_memory(i):
    data = bytearray([i+1]) * (20 * 1024 * 1024)
    assert sum(data[::4096]) == 5120 * (i+1)


@pytest.mark.parametrize("i", range(6))
def test_large(i, tmp_path):
    payload = bytes([i]) * (4 * 1024 * 1024)
    f = tmp_path / "large"
    f.write_bytes(payload)
    assert zlib.crc32(f.read_bytes()) == zlib.crc32(payload)


@pytest.mark.parametrize("i", range(6))
def test_artifact(i):
    payload = bytes([i+9]) * (2 * 1024 * 1024)
    path = Path(os.environ["SP_ART"]) / f"{i}.bin"
    path.write_bytes(payload)
    assert path.stat().st_size == len(payload)
