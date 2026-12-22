# YU-RIS historical compatibility inventory

The [official history](https://yu-ris.net/history/) records 421 dated entries
from 2002-06-11 through 2026-09-30, with 403 distinct historical YU-RIS/ERIS
identifier pairs and 348 distinct first-column labels. Those counts do not
represent publicly released or currently obtainable artifacts. A missing ERIS label means
the historical heading did not give one. Some engine labels recur on
different dates; the dated rows preserve that distinction. Changelog entries
are not evidence of available binary distributions or support.

## Pre-0.203 source compatibility

The author's [0.203 release notice](https://yu-ris.net/forum/yu-risbbslog/yu-risbbslog.cgi?mode=allread&no=412&page=0)
documents the old `CGCOLOR` RGB coordinate probe being absorbed by
`CGINFO`. The native loose-source adapter now accepts the documented
`MODE=1 RGB=1` form with explicit X and Y, and uses the same CrySirror
layer color query as the newer command. No unrelated selectors are
accepted. The authored test compares both forms and checks an
out-of-bounds point. This is single-command evidence, not a run of a
pre-0.203 original distribution.

## Publication is independent of sample acquisition

The [β1 changelog](https://yu-ris.net/history/index_b1.html) records the
start of free beta distribution at 0.090 on 2003-05-02. The inventory has
107 earlier historical rows, including 18 entries before the changelog’s
first YU-RIS 0.001 entry. The early rows do not establish public availability.
The [β2 changelog](https://yu-ris.net/history/index_b2.html) similarly
records free distribution at 0.203/0.01.

The [official support-thread archive](https://yu-ris.net/forum/yu-risbbslog/yu-risbbslog.cgi?mode=allread&no=412&page=0)
has incomplete entries, marked `(未)`, for 0.203/0.02, 0.203/0.03,
0.204/0.04, 0.205/0.05, 0.206/0.06 and 0.208/0.08. Their bodies say the
author plans to write them later; these entries do not establish whether
an artifact was publicly distributed. The separate
[0.207/0.07 announcement](https://yu-ris.net/forum/yu-risbbslog/yu-risbbslog.cgi?mode=msgview&no=439&oya=412&page=0&reno=412)
does affirm release, but no reference sample was obtained in this audit.
Two contemporary reports establish that at least some public drops included
loose authoring samples: the [0.200 report](https://yu-ris.net/forum/yu-risbbslog/yu-risbbslog.cgi?mode=allread&no=381&page=120)
gives the environment version as 0200 and reports an extracted sample
running; the author explicitly corrected the poster that 0.200 was not
yet β2. The [0.207/0.07 report](https://yu-ris.net/forum/yu-risbbslog/yu-risbbslog.cgi?mode=allread&no=443&page=0)
uses the download label `0207_007` and names
`script/eris/eris_lib/system/es_opeffect.yst`. The author's separate
release post for 0.209/0.09 announces save/load and three new sample
buttons. These are leads for locating exact original distributions,
not results from running those versions in CrySirror. No usable archive
for any of these three revisions was obtained in this pass.

None of these publication observations implies runtime compatibility.

The [official β1 changelog](https://yu-ris.net/history/index_b1.html)
records 0.147 on 2005-01-14 and 0.148 on 2005-05-08. At the latter
boundary it documents moving from `THREAD`/`THREADEND` to
`TASK`/`TASKEND` and from `CHANGE`/`COPY` to
`CGSWAP`/`CGCOPY`. This is release-specific grammar evidence, not
proof of compatibility with the old engine. The author's forum mentioned
a separate 0.147 `MOVIE2` sample; the announced transfer returned 404
(Firstia) and 500 (current site) to the read-only checks. No reference
source was obtained or executed.

The per-entry [inventory](yuris-release-inventory.csv) can be regenerated
with `python3 tools/audit_yuris_releases.py docs/validation/yuris-release-inventory.csv`.
The upstream Japanese HTML is decoded as CP932. It is not the program's
proof of runtime behavior; the [sample matrix](yuris-eris-release-matrix.md)
describes the verified native routes separately.

| Evidence | Results |
| --- | --- |
| Official ERIS authoring distributions with Metal title and dialogue | 5 (β3 0.285/0.85 and 0.292/0.92, β4.5 0.466/0.19, β4.7 0.479/0.14, β4.8 0.495/0.32) |
| Additional official 0.276 plain YST demo bundle | 11 demos in the bundle; eleven distinct stock demo routes verified with native Runtime or CrySirror Metal evidence: 001 tutorial through its authored ending, including numbered-save persistence and actual Z/alpha-gated click, 002 authored menu/Exit, all three branches, and Park playthrough through the ending, 003 keyboard title-to-game movement and firing, spawned-enemy collision, return to title and fresh round, 004 right-click script-position rewind and ending, 005 scale/rotation through the ending, 006 pixel-alpha drag, 007 concurrent text analysis through the ending, and 008 mouse maze loss/retry and ending, and 010 real monitor-sized native window with four moving sprites, logical Metal readback and original pointer exit (no swapchain presentation in the background session) plus 009 SWF and 011 SWF/FLV with author-supplied test media ([details](yuris-yst-0276.md)). These passes are scoped to the listed behavior. |
| Other dated entries without a reference sample identified in this audit | 415 |
| Verified loose compiled YBN / unprotected packaged YPF | 0 / 0 (loader and lowering implemented, [self-encoded tests only](yuris-compiled-ysbin.md)) |

The 0.276 developer demos are separate from the later 0.292 ERIS route. Native loose YST now has a bounded self-contained SWF bridge over
the existing Ruffle backend. 009's
referenced SWF and 011's required companion FLV are absent from the stock
bundle. As their authoring notes require, the 009/011 route checks supply
authored media in those slots. The unchanged 011 SWF uses a scoped sibling
binding and the [shared FLV/Spark decoder](shared-flv.md).
Do not assume support for native YST demos, or for other dated versions,
from an ERIS title and dialogue pass.

[Firstia's publishing guide](https://yu-ris.net/manual/eris/html/tutorial/chap07/04.html)
treats standalone compiled scripts and distribution archives as separate
inputs. The [format author's forum post](https://yu-ris.net/forum/yu-risbbslog/yu-risbbslog.cgi?mode=allread&no=1028&page=0)
describes encryption in YPF. [The author also notes](https://yu-ris.net/forum/yu-risbbslog/yu-risbbslog.cgi?list=new&mode=msgview&no=375&oya=368&reno=374)
revisions to the YPF/YBN formats; a future test on a confirmed unprotected
sample applies only to its verified format revision. A YBN loader for the
two YSTB layouts seen in the 0.292 and 0.495 engines now exists, but no
original compiled title has been run, and the inventory does not count it.

The [E-mote bridge](yuris-eris-emote.md) uses the existing native Eluna
backend and has separate author-created plaintext-model evidence. It does not
change the official β4.8 E-mote model result or the compiled/package totals.
