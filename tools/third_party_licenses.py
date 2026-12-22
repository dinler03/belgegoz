#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 dinler03
"""THIRD_PARTY_LICENSES.md dosyasını Cargo bağımlılıklarından üretir.
Çalıştırma (proje kökünden): python3 tools/third_party_licenses.py"""
import json, re, subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGETS = ("x86_64-unknown-linux-gnu", "x86_64-pc-windows-gnu")
NAMES = re.compile(r"^(licen[sc]e|copying|copyright|notice|unlicense|ofl|ufl)", re.I)

MUSL_MIT = """Copyright © 2005-2020 Rich Felker, et al.

Permission is hereby granted, free of charge, to any person obtaining
a copy of this software and associated documentation files (the
"Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to
permit persons to whom the Software is furnished to do so, subject to
the following conditions:

The above copyright notice and this permission notice shall be
included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


ZIG_MIT = """The MIT License (Expat)

Copyright (c) Zig contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE."""


def shipped(target):
    """Programa derlenen paketler (dev ve build bağımlılıkları hariç)."""
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--features", "gui", "--filter-platform", target], cwd=ROOT))
    pkgs = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = meta["resolve"]["root"]
    seen, todo = set(), [root]
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return [pkgs[i] for i in seen - {root}]

def main():
    packages = {(p["name"], p["version"]): p for t in TARGETS for p in shipped(t)}
    texts, missing, rows = {}, [], []
    for (name, version), p in sorted(packages.items()):
        base = Path(p["manifest_path"]).parent
        files = sorted(f for f in base.rglob("*")
                       if f.is_file() and NAMES.match(f.name) and f.suffix.lower() in ("", ".md", ".txt", ".mit", ".apache"))
        if p.get("license_file"):
            files.append((base / p["license_file"]).resolve())
        label = f"{name} {version}"
        for f in dict.fromkeys(files):
            body = f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
            if body:
                texts.setdefault(body, []).append(f"{label} ({f.name})")
        if not files:
            missing.append((label, p))
        rows.append(f"| {name} | {version} | {p['license'] or 'bkz. paket'} | {p['repository'] or '-'} |")

    out = ["# Üçüncü taraf lisansları", "",
           "BelgeGöz GPL-3.0-or-later lisanslıdır ([LICENSE](LICENSE)). Derlenen programlar aşağıdaki",
           "üçüncü taraf bileşenleri de içerir; her biri kendi lisansına tabidir. Birden çok lisans seçeneği sunan",
           "(`OR`) paketler, o seçeneklerden biri altında kullanılır.", "",
           "Bu dosya `tools/third_party_licenses.py` ile üretilir; bağımlılıklar değişince yeniden üretin.", "",
           "## Diğer bileşenler", "",
           "- Liberation Sans yazı tipi: SIL Open Font License ([assets/LICENSE-Liberation.txt](assets/LICENSE-Liberation.txt)).",
           "- Rust standart kütüphanesi: MIT veya Apache-2.0 (https://github.com/rust-lang/rust).",
           "- Windows programları, MinGW-w64 çalışma zamanını (https://www.mingw-w64.org) ve GCC çalışma zamanı",
           "  kitaplığını (GCC Runtime Library Exception) içerir.",
           "- GİB logoları Gelir İdaresi Başkanlığı'na aittir; bu dosyadaki hiçbir lisansın kapsamında değildir.",
           "- Linux `belgegoz-cli` programı, musl libc'yi (https://musl.libc.org) statik olarak içerir. MIT lisansı:", "",
           "~~~~~~text", MUSL_MIT, "~~~~~~", "",
           "- Linux arayüzü (`belgegoz`) zig araç zinciriyle (https://ziglang.org) bağlanır ve zig çalışma zamanı",
           "  yardımcılarını içerebilir. MIT lisansı:", "",
           "~~~~~~text", ZIG_MIT, "~~~~~~", "",
           f"## Rust paketleri ({len(rows)})", "", "| Paket | Sürüm | Lisans | Kaynak |", "|---|---|---|---|", *rows, ""]
    if missing:
        out += ["## Paket içinde lisans metni bulunmayanlar", "",
                "Aşağıdaki paketler yayımlarında lisans dosyası taşımıyor. Lisans türü ve yazarları paket bilgisinden",
                "alınmıştır; standart metinler SPDX listesindedir (https://spdx.org/licenses/).", ""]
        out += [f"- {l}: {p['license']} — {', '.join(p['authors']) or 'yazar belirtilmemiş'}" for l, p in missing]
        out.append("")
    # Lisans dosyası taşımayan paketler için gerekli metinler
    apache = Path("/usr/share/common-licenses/Apache-2.0")
    if any("Apache-2.0" in (p["license"] or "") for _, p in missing) and apache.exists():
        texts.setdefault(apache.read_text().strip(), []).append(
            "Apache-2.0 standart metni (yukarıda lisans metni bulunmayan Apache-2.0 seçenekli paketler)")
    for label, p in missing:
        if label.startswith("qrcodegen "):
            src = (Path(p["manifest_path"]).parent / "src/lib.rs").read_text(encoding="utf-8")
            head = src[: src.index("*/")]
            body = "\n".join(re.sub(r"^\s*/?\* ?", "", l) for l in head.splitlines()).strip()
            texts.setdefault(body, []).append(f"{label} (src/lib.rs başlığı)")
    out += ["## Lisans metinleri", ""]
    for body, users in sorted(texts.items(), key=lambda kv: kv[1][0]):
        fence = "~~~~~~"
        out += [f"### {users[0]}", "", "Geçerli olduğu paketler: " + ", ".join(users), "", fence + "text", body, fence, ""]
    (ROOT / "THIRD_PARTY_LICENSES.md").write_text("\n".join(out), encoding="utf-8")
    print(len(rows), "paket,", len(texts), "metin,", len(missing), "metinsiz:", [l for l, _ in missing])

if __name__ == "__main__":
    main()
