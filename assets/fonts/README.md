# Bundled fonts

Static TrueType (glyf) instances only: no variable fonts, no OTF/CFF (ab_glyph, ttf-parser, krilla subsetting and
DirectWrite want static glyf outlines).

| File | Face | Source | Version | SHA-256 | Licence |
|---|---|---|---|---|---|
| `Inter-Regular.ttf` | Inter Regular (interface) | github.com/rsms/inter, release `v4.1`, `Inter-4.1.zip`, `extras/ttf/` | 4.001 | `40d692fce188e4471e2b3cba937be967878f631ad3ebbbdcd587687c7ebe0c82` | SIL OFL 1.1, `LICENSE-inter.txt` |
| `Inter-SemiBold.ttf` | Inter SemiBold (the family "bold") | same | 4.001 | `78a843fade9d4612a5567302fb595b56976eb5fcebf4fea5a5912d638bafcde3` | same |
| `RobotoMono-Regular.ttf` | Roboto Mono Regular (monospace) | github.com/googlefonts/robotomono, tag `v3.001` (commit `111eb14e367888c9374da4da0b018e72cf8ac46d`; the files are the same blobs as in main at `7bf0b33`), `fonts/ttf/` | 3.001 | `af0bff7599c3df3831755c16e39b3c496df74b8c8d8a1161b14dc8461be17cb4` | SIL OFL 1.1, `LICENSE-robotomono.txt` |
| `RobotoMono-Italic.ttf` | Roboto Mono Italic (the family "mono-italic": italic channel names) | same | 3.001 | `4549325cd2d10938d37d63eba2aaca7c2e16e48322dc767576eab45e512b6ad2` | same |
| `RobotoMono-Bold.ttf` | Roboto Mono Bold (the family "mono-bold": bold channel names) | same | 3.001 | `3ecf35e5e87accc7578b605d1f5f0bc30d88b195d6807bec8a0c57f6aa95c4db` | same |
| `RobotoMono-BoldItalic.ttf` | Roboto Mono Bold Italic (the family "mono-bold-italic": bold italic channel names) | same | 3.001 | `a0f16567447311eaf42a35f6c50eb64b911694b42f1b01038e3b7e92c20f131d` | same |
| `DejaVuSans.ttf` | DejaVu Sans, the last fallback | see `LICENSE-dejavu.txt` | | | `LICENSE-dejavu.txt` |

Coverage (checked with fontTools against the code's non-ASCII characters): both cover Ukrainian (і ї є ґ and capitals);
Inter has U+2081 (₁), U+2082, arrows, ▲ ▼ ▶ ◀, ✓, ±, °, Ω, µ; Roboto Mono has no subscript digits, arrows, triangles or
✓, so the monospace family falls back to Inter, then DejaVu Sans. Neither Inter nor Roboto Mono has the maths
and box-drawing signs ∈ ∓ ∠ ∩ ∪ ∿ ≲ ⌈⌉⌊⌋ ─ └ ┴ ═ ╠ ╦ ╩ ╬ ▸ ▾ ◻ ⚡ ✕ — DejaVu Sans supplies them. ⛔, CJK and
full-width letters (test strings) are in none of the bundled faces.
