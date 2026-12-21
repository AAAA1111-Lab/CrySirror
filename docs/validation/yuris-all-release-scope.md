# YU-RIS historical compatibility inventory

The [official history](https://yu-ris.net/history/) records 421 dated entries
from 2002-06-11 through 2026-09-30, with 403 distinct published YU-RIS/ERIS
version labels and 348 distinct YU-RIS labels. A missing ERIS label means
the historical heading did not give one. Some engine labels recur on
different dates; the dated rows preserve that distinction. Changelog entries
are not evidence of available binary distributions or support.

The per-entry [inventory](yuris-release-inventory.csv) can be regenerated
with `python3 tools/audit_yuris_releases.py docs/validation/yuris-release-inventory.csv`.
The upstream Japanese HTML is decoded as CP932. It is not the program's
proof of runtime behavior; the [sample matrix](yuris-eris-release-matrix.md)
describes the verified native routes separately.

| Evidence | Results |
| --- | --- |
| Official ERIS authoring distributions with Metal title and dialogue | 4 (β3 0.292/0.92, β4.5 0.466/0.19, β4.7 0.479/0.14, β4.8 0.495/0.32) |
| Additional official 0.276 plain YST demo bundle | 11 demos in the bundle; six distinct stock routes verified in the native release Runtime and CrySirror Metal desktop: 002 menu and dialogs through its authored Exit, 004 right-click script-position rewind and ending, 005 scale/rotation through the ending, 006 pixel-alpha drag, 007 concurrent text analysis through the ending, and 008 mouse maze loss/retry and ending ([details](yuris-yst-0276.md)). These passes are scoped to the listed behavior. |
| Other dated entries without a reference sample identified in this audit | 416 |
| Verified loose compiled YBN / unprotected packaged YPF | 0 / 0 |

The 0.276 developer demos are separate from the later 0.292 ERIS route.
Do not assume support for native YST demos, or for other dated versions,
from an ERIS title and dialogue pass.

[Firstia's publishing guide](https://yu-ris.net/manual/eris/html/tutorial/chap07/04.html)
treats standalone compiled scripts and distribution archives as separate
inputs. The [format author's forum post](https://yu-ris.net/forum/yu-risbbslog/yu-risbbslog.cgi?mode=allread&no=1028&page=0)
describes encryption in YPF. [The author also notes](https://yu-ris.net/forum/yu-risbbslog/yu-risbbslog.cgi?list=new&mode=msgview&no=375&oya=368&reno=374)
revisions to the YPF/YBN formats; a future test on a confirmed unprotected
sample applies only to its verified format revision. The inventory does not
claim a YBN/YPF loader or process protected data.

The [E-mote bridge](yuris-eris-emote.md) uses the existing native Eluna
backend and has separate author-created plaintext-model evidence. It does not
change the official β4.8 E-mote model result or the compiled/package totals.
