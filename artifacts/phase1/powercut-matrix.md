# Power-cut matrix — `spec/boot-ab-v1.md` §10

**Status: RUN — the whole suite executed to completion on 2026-12-06, 12:22–12:37 UTC.**
Raw log: `artifacts/phase1/powercut-tests.log` (the suite's own stdout, ANSI
stripped). Result line of the run: `power-cut matrix (W0-W8): FAILED`
(55 assertions passed, 2 failed).

Every one of the 19 rows below ran in this run. Each row's serial line is quoted
verbatim from that row's own next-boot log (`<row>.log` in the suite's work
directory, `/opt/argus-test/powercut/`) or, where the row also asserts on the cut,
from its cut log (`<row>.cut.log`). A row is PASS only where the §10 literal is
literally present in the log; the one row whose expected line did not appear is
recorded as FAIL. No row is NOT RUN.

Every cut row reported exit status 0 from `tests/powercut.py`, i.e. the loader put
the step byte on port `0xF4` and the harness cut the VM there: no cut row hit the
120 s timeout, and no boot was repeated for a missing loader banner (the
"firmware never launched the loader" retry in `tests/lib.sh` fired zero times).

## Rows

| Step | Injected fault | Next boot (as printed) | Verdict |
|---|---|---|---|
| W0 (a) | `[SIMULAT]` sector tear at 128 B in copy A of the bootstrap record | `stage=meta event=corrupt detail="copy A crc fail, copy B absent" code=E_AB_CORRUPT path=\ARGUS\AB.META` and `stage=state event=transition from=UNKNOWN to=RECOVERY trigger=metadata_refused code=E_AB_CORRUPT`; no `[ARGUS-KERNEL] stage=entry event=banner` in the log | PASS: both copies named, no guessed boot, no kernel loaded |
| W0 (b) | real cut between copy A and copy B of the bootstrap (port 0xF4 = 0x02) | cut log: `stage=bootstrap event=copy_written copy=A seq=1 offset=0x0 verified=1`. Next boot: `stage=meta event=loaded seq=1 copy=A detail="copy B absent" epoch=1 state=STABLE attempts=0 default=A candidate=- last_good=A pending_floor=0` and `[ARGUS-LOADER] stage=handoff event=jump` | PASS: copy A durable, boot continued from it |
| W1 (a) | `[SIMULAT]` sector tear at 128 B in the target copy of the candidate commit | `stage=meta event=loaded seq=40 copy=A epoch=1 state=STABLE ...`, `stage=meta event=copy_torn copy=B crc_stored=0x6993ea47 detail="using copy A seq=40"`, `stage=meta event=state state=STABLE ...`; `[ARGUS-LOADER] stage=handoff event=jump` | PASS: torn copy B reported, previous record used, no candidate |
| W1 (b) | real cut after `Flush`, before the read-back (port 0xF4 = 0x91) | cut log: `stage=commit event=flushed step=W1 seq=41 target=B attempt=1`. Next boot: `stage=meta event=loaded seq=41 copy=B epoch=1 state=CANDIDATE_READY attempts=0 default=A candidate=B last_good=A pending_floor=0`; kernel banner present | PASS: state as read from media, kernel booted |
| W2 (a) | `[SIMULAT]` sector tear at 128 B in the target copy of attempt 1 | `stage=meta event=copy_torn copy=B crc_stored=0xe7623359 detail="using copy A seq=41"`, `stage=attempt event=not_consumed slot=B attempts_used=0 of=3 detail="attempt increment not durable, no handoff occurred"` | PASS: torn copy reported, attempt not durable, candidate still READY |
| W2 (b) | real cut after the attempt commit, before handoff (port 0xF4 = 0x92) | cut log: `stage=commit event=begin step=W2 seq=42 target=B offset=0x1000 bytes=4096`. Next boot: `stage=attempt event=consumed slot=B attempts_used=2 of=3 nonce=000000000000002b` | PASS: attempt 1 was durable |
| W3 (a) | `[SIMULAT]` sector tear at 128 B in the target copy of attempt 2 | `stage=meta event=copy_torn copy=B crc_stored=0x9ad37e2d detail="using copy A seq=42 attempts_used=1"` | PASS: torn copy reported, only the last commit lost |
| W3 (b) | real cut after the attempt commit, before handoff (port 0xF4 = 0x93) | `stage=attempt event=consumed slot=B attempts_used=3 of=3 nonce=000000000000002c` | PASS: attempt 2 was durable |
| W4 | real cut after the third attempt commit, before handoff (port 0xF4 = 0x94) | `stage=rollback event=exhausted slot=B attempts_used=3 target=A` and `stage=state event=transition from=CANDIDATE_TRYING to=ROLLBACK trigger=exhausted` | PASS: rollback, not a fourth attempt |
| W5 (a) | `[SIMULAT]` sector tear at 128 B in the target copy of the rollback commit | `stage=meta event=copy_torn copy=B crc_stored=0x86fa2ce1 detail="using copy A seq=44 attempts_used=3"`, `stage=rollback event=retry detail="previous commit torn, exhausting again" attempts_used=3 slot=B`, `stage=rollback event=exhausted slot=B attempts_used=3 target=A` | PASS: rollback repeated identically, exhaustion decided again |
| W5 (b) | real cut after the rollback commit and its log line (port 0xF4 = 0x75) | cut log: `to=ROLLBACK trigger=exhausted`. Next boot: `stage=rollback event=confirmed detail="rollback already durable, the stable slot boots" slot=A`; `[ARGUS-LOADER] stage=handoff event=jump` | PASS: rollback durable, stable slot booted |
| W6 (a) | `[SIMULAT]` sector tear at 128 B in the target copy of the promotion commit | `stage=promote event=retry detail="promotion re-derived from the state on media, re-committing"`, then `stage=promote event=ok from=A to=B security_version=2 pending_floor=2 seq=43` | PASS: promotion re-derived, re-committed and succeeded |
| W6 (b) | real cut after the promotion commit and its log line (port 0xF4 = 0x76) | cut log: `stage=promote event=ok from=A to=B security_version=2 pending_floor=2 seq=43`. Next boot: `stage=meta event=state state=STABLE default=B candidate=- ... pending_floor=2`, `stage=floor event=raised from=1 to=2 trigger=pending_floor copy=1` | PASS: new default slot, floor raised from the journal |
| W7 (a) | real cut between the two floor copies (port 0xF4 = 0x18) | cut log carries no `stage=floor event=raised` — the cut landed before the floor write. Next boot: `stage=meta event=loaded seq=43 copy=A ... pending_floor=2`, `stage=floor event=raised from=1 to=2 trigger=pending_floor copy=1`, `stage=floor event=pending_cleared seq=44 floor=2` | **FAIL**: the §10 line `stage=floor event=pending retry=1 detail="floor copy 1 written, copy 2 not"` was not produced |
| W7 (b) | `[SIMULAT]` sector tear at 16 B in floor copy 2 | `stage=floor event=pending retry=1 detail="floor copy 2 torn, copy 1 used" copy1=1`, then `stage=floor event=raised from=1 to=2 trigger=pending_floor copy=1` | PASS: floor raised from copy 1 |
| W8 (a) | `[SIMULAT]` sector tear at 128 B in the target copy of the pending_floor clear | `stage=meta event=copy_torn copy=B crc_stored=0x2f2dbaa7 detail="using copy A seq=43"`, `stage=floor event=already_raised floor=2 pending=2 detail="clearing pending"` | PASS: journal still set, floor already there |
| W8 (b) | real cut after the journal clear and its log line (port 0xF4 = 0x79) | cut log: `stage=floor event=pending_cleared seq=44 floor=2`. Next boot: `stage=meta event=loaded seq=44 copy=B epoch=1 state=STABLE attempts=0 default=B candidate=- last_good=B pending_floor=0`; `[ARGUS-LOADER] stage=handoff event=jump` | PASS: nothing left pending, normal boot |

Totals: **18 of 19 rows PASS, 1 FAIL (W7a)**; 55 assertions passed, 2 failed.

## W7a — observed, and it deviates from §10

§10 says a cut between the two floor copies leaves copy 1 written and copy 2 not,
and the next boot must print
`stage=floor event=pending retry=1 detail="floor copy 1 written, copy 2 not"`.
This run printed that line nowhere. At the `0x18` boundary the cut log contains
no floor line at all, so the VM was stopped before the first floor copy was
written; the boot after the cut then wrote both floor copies itself
(`stage=floor event=raised from=1 to=2 trigger=pending_floor copy=1`, then
`stage=floor event=pending_cleared seq=44 floor=2`) and the journal was already
clear. The row is recorded as FAIL, not reworded into a pass: the §10 recovery
line for "copy 1 written, copy 2 not" is still unproven, and the `0x18` marker
does not currently land between the two floor writes on this build.

## Note on the earlier host/firmware artefact

The previous run of this suite left W2b, W5b, W6b and W7a with zero-byte or
banner-less next-boot logs: OVMF never reached BDS, so the loader was never
launched (`fsck.vfat` clean, both ESP files intact, the same image booting on
retry). That was a host/firmware artefact, not a product defect, and the standing
hypothesis was a stale/blank `OVMF_VARS` file. **It did not recur in this run**:
`tests/lib.sh`'s "the firmware never launched the loader" retry fired zero times,
and all 19 rows produced loader output. The leftover files `/tmp/varsblank.log`
(has `BdsDxe: loading ...` plus 213 loader lines) and `/tmp/varszero.log` (a
next-boot log with no firmware lines at all) are from that earlier investigation
and do not by themselves confirm the VARS hypothesis; it remains the hypothesis,
not a finding.

## A/B format suite (`tests/ab-tests.sh`) — earlier run, not re-run here

Unchanged from the previous session; full log `artifacts/phase1/ab-tests.log`.
`AB.META format and read rules (T01-T08): PASSED`, `AB_RC=0`.
