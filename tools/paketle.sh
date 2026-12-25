#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 dinler03
# Sürüm arşivini paket/ altına yazar; arşivde yalnız program ve lisanslar bulunur.
# Kullanım: bash tools/paketle.sh <paket adı> <linux|windows> <program yolu> <etiket>
set -euo pipefail
ad="$1-$4-$2-x86_64" program=$(basename "$3")
mkdir -p "hazirlik/$ad" paket
cp "$3" "hazirlik/$ad"
python3 tools/lisanslar.py "$2" "$1" "$4" > "hazirlik/$ad/LISANSLAR.txt"
if [ "$2" = linux ]; then
  tar -czf "paket/$ad.tar.gz" -C "hazirlik/$ad" "$program" LISANSLAR.txt
else
  (cd "hazirlik/$ad" && zip "../../paket/$ad.zip" "$program" LISANSLAR.txt)
fi
