"""Additional offline checks for our single-stream Inno 6.4 and portable builds."""

import hashlib
import lzma
from pathlib import Path
from zipfile import ZipFile

BUILD = Path("_mesonbuild/extreme-preview")
RUNTIME = BUILD / "win-runtime"


def check_installer(path, expected):
    # Our Inno script uses one solid LZMA2 block for win-runtime. Inno can
    # transform relative calls in executables before compression, preserving
    # lengths. This tests stream integrity and size, not individual Inno hashes.
    with path.open("rb") as binary:
        prefix = binary.read(2 << 20)
        assert prefix.startswith(b"MZ") and b"Inno Setup Setup Data" in prefix
        binary.seek(prefix.index(b"zlb\x1a") + 4)
        prop = binary.read(1)[0]
        assert prop <= 30, "Unexpected LZMA2 dictionary"
        size = (2 | (prop & 1)) << (prop // 2 + 11)
        decoder = lzma.LZMADecompressor(
            format=lzma.FORMAT_RAW,
            filters=[dict(id=lzma.FILTER_LZMA2, dict_size=size)],
        )
        total = 0
        while not decoder.eof:
            data = binary.read(1 << 20) if decoder.needs_input else b""
            assert data or not decoder.needs_input, "Incomplete installer payload"
            total += len(decoder.decompress(data, max_length=4 << 20))
            assert total <= expected
        assert total == expected, (total, expected)
        binary.seek(-len(decoder.unused_data), 1)
        assert b"Inno Setup Setup Data" in binary.read(2 << 20)
        print(f"Inno solid stream decoded: {total} bytes")


def check_portable(path, files):
    prefix = "Rnote Plus Extreme Preview Portable/app/"
    with ZipFile(path) as archive:
        names = archive.namelist()
        assert len(set(names)) == len(names), "Duplicate ZIP entries"
        app = {
            entry.filename.removeprefix(prefix)
            for entry in archive.infolist()
            if entry.filename.startswith(prefix) and not entry.is_dir()
        }
        assert app == files.keys(), app ^ files.keys()
        for name, source in files.items():
            with archive.open(prefix + name) as packed, source.open("rb") as original:
                assert (
                    hashlib.file_digest(packed, "sha256").digest()
                    == hashlib.file_digest(original, "sha256").digest()
                ), name
        print(f"Portable runtime matched: {len(files)} files")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run with Python assertions enabled")
    files = {
        p.relative_to(RUNTIME).as_posix(): p for p in RUNTIME.rglob("*") if p.is_file()
    }
    for name in ("rnote-plus-extreme", "rnote-plus-extreme-cli"):
        image = files[f"bin/{name}.exe"].read_bytes()
        offset = int.from_bytes(image[60:64], "little")
        assert image[offset : offset + 6] == b"PE\0\0\x64\x86", name
        if name == "rnote-plus-extreme":
            assert b"export-performance" in image
    check_installer(
        BUILD / "rnote-plus-extreme-win-installer.exe",
        sum(p.stat().st_size for p in files.values()),
    )
    check_portable(BUILD / "rnote-plus-extreme-win-portable-x64.zip", files)
