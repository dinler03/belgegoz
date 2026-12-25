#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 dinler03
"""64 bitlik Windows programında 32 bitlik yer değiştirme (HIGHLOW) kaydı olmadığını denetler.

binutils 2.44 öncesi bağlayıcı, iş parçacığına özel veri konumlarını yanlışlıkla bu kayıtla işaretler;
Windows programı rastgele bir adrese yüklerken o değerleri bozar ve program açılışta çöker.
Kullanım: python3 tools/pe_denetle.py <program.exe>..."""
import struct
import sys
from pathlib import Path

HIGHLOW = 3


def relocation_types(data):
    """.reloc bölümündeki her kaydın türünü verir."""
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    count, opt_size = struct.unpack_from("<H", data, pe + 6)[0], struct.unpack_from("<H", data, pe + 20)[0]
    opt = pe + 24
    if data[:2] != b"MZ" or struct.unpack_from("<H", data, opt)[0] != 0x20B:
        raise ValueError("64 bitlik bir Windows programı değil")
    rva, size = struct.unpack_from("<II", data, opt + 112 + 8 * 5)
    if not size:
        raise ValueError("yer değiştirme tablosu yok")
    for i in range(count):
        vsize, va, raw_size, raw = struct.unpack_from("<IIII", data, opt + opt_size + 40 * i + 8)
        if va <= rva < va + max(vsize, raw_size):
            break
    else:
        raise ValueError("yer değiştirme tablosu hiçbir bölümde değil")
    at = raw + rva - va
    end = at + size
    while at < end:
        _, block = struct.unpack_from("<II", data, at)
        if not block:
            break
        for (entry,) in struct.iter_unpack("<H", data[at + 8 : at + block]):
            yield entry >> 12
        at += block


def main(paths):
    if not paths:
        sys.exit(__doc__)
    failed = False
    for path in paths:
        bad = sum(t == HIGHLOW for t in relocation_types(Path(path).read_bytes()))
        print(f"{Path(path).name}: {bad} hatalı kayıt" if bad else f"{Path(path).name}: temiz")
        failed |= bool(bad)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main(sys.argv[1:])
