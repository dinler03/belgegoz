#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 dinler03
"""Sürüm paketine konan düz metin LISANSLAR.txt dosyasını standart çıktıya yazar.
Kullanım: python3 tools/lisanslar.py <linux|windows> <belgegoz|belgegoz-cli> <etiket>"""
import re, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

def read(path):
    return (ROOT / path).read_text(encoding="utf-8").strip()

def title(text):
    return f"\n\n===== {text} =====\n"

def components(third, system, program):
    """"Diğer bileşenler" maddelerinden yalnız bu pakettekileri bırakır."""
    section = third[third.index("## Diğer bileşenler"):third.index("## Rust paketleri")]
    bullets = ["- " + b.strip() for b in section.split("\n- ")[1:]]
    only = {"MinGW-w64": system == "windows",
            "musl libc'yi": system == "linux" and program == "belgegoz-cli",
            "zig araç zinciriyle": system == "linux" and program == "belgegoz"}
    for key in only:
        if not any(key in b for b in bullets):
            sys.exit(f"THIRD_PARTY_LICENSES.md içinde '{key}' maddesi bulunamadı")
    return "\n".join(b for b in bullets if all(wanted for key, wanted in only.items() if key in b))

def plain(text):
    """Yalnız depoda anlamlı olan Markdown işaretlerini düz metne çevirir."""
    text = text.replace("([assets/LICENSE-Liberation.txt](assets/LICENSE-Liberation.txt))", "(metni en sonda)")
    text = re.sub(r"^~~~~~~(text)?$", "-" * 40, text, flags=re.M)
    return re.sub(r"^#{2,3} ", "", text, flags=re.M)

def main():
    system, program, tag = sys.argv[1:]
    third = read("THIRD_PARTY_LICENSES.md")
    print(f"BelgeGöz {tag.removeprefix('v')}: lisanslar")
    print(f"Kaynak kod: https://github.com/dinler03/belgegoz/tree/{tag}")
    print(title("BelgeGöz lisansı: GPL-3.0-or-later"))
    print(read("LICENSE"))
    print(title("Üçüncü taraf bileşenler"))
    print("Program aşağıdaki bileşenleri de içerir; her biri kendi lisansına tabidir. Birden çok lisans")
    print("seçeneği sunan (OR) paketler, o seçeneklerden biri altında kullanılır.\n")
    print(plain(components(third, system, program)).replace("`", ""))
    print()
    print(plain(third[third.index("## Rust paketleri"):]))
    print(title("Liberation Sans yazı tipi: SIL Open Font License"))
    print(read("assets/LICENSE-Liberation.txt"))

if __name__ == "__main__":
    main()
