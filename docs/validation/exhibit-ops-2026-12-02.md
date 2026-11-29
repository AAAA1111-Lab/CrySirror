# ExHibit operation coverage, 2026-12-02

Scope: native operations and services implemented from the original
residents (Famisupi `ExHIBIT.exe` v1 code, Midori 2011 `resident.dll`), read
as data in IDA. No game was launched for this work.

## Implementation

- v1 TmAsyncDraw effects 18/19/20 map to the shared scene transition
  `centre_reveal` (`TransitionEffect::CentreReveal`, wipe code 913).
- v1 quake (0x88), Parax2 (0x97–0x9b), raster (0x93–0x96), still/enterStill
  (0x61/0x62), playVideo (0x70), CG/character/video galleries (native 42
  selectors 0/1/4), DLT clip queue (0x79), ranged input control (0x8b),
  question window (0x15 with defSelect 0x2e), draw surface filters
  (flags 0xcfc), flashback forms (effects −2/−3), enterClip mirror flags.
- Shared capability additions: `LookupIndex::WeightedRgbDivided` in
  `crysirror-image` luma lookup; `centre_reveal` in `crysirror-scene` and
  `wipe.wgsl`.
- 2011 plain say (0x1c) prints into the selected printer frame's body and
  name glyph planes with the definition's colours and drop shadows; message
  clear (0x1e), loop effects (0x36/0x37) and move/fade channels
  (0x64/0x65/0x69/0x6a) through the 2011 layer table.

## Compilation

`cargo test --release -p crysirror-exhibit`: 160 passed, 5 ignored
(the ignored tests need local installations).

## Behavior evidence

Static only. The opt-in census (`corpus_parser_census`, environment
`CRYSIRROR_EXHIBIT_CENSUS_GAME`) walks every installed RLD and counts
parser admissions; it executes nothing. Famisupi: 57,110 admitted and
145 rejected records (from 56,020 / 1,235). Midori: 40,108 admitted and
11,689 rejected (from 9,257 / 42,540).
No rendering, audio or input behavior of these paths was observed in a
running game; the deviations are listed in SATD-exhibit-rld.
