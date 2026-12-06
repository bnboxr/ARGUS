# Power-cut matrix — `spec/boot-ab-v1.md` §10

**Status: RUN — the whole suite executed to completion on 2026-12-06.**
Raw log: `artifacts/phase1/powercut-tests.log` (the suite's own stdout, ANSI
codes intact). Result line of the run: `power-cut matrix (W0-W8): FAILED`
(24 assertions passed, 25 failed).

Every row below ran. The serial lines are quoted verbatim from that row's own
next-boot log (`<row>.log` in the suite's work directory) or, where marked, from
its cut log. Where a row's boot printed no `[ARGUS-AB]` line at all, the row says
so instead of quoting something that is not there. Rows whose expected §10 line
did not appear are recorded as FAIL, not reworded into a pass.

## Rows

| Step | Injected fault | Next boot (as printed) | Verdict |
|---|---|---|---|
| W0 (a) | `[SIMULAT]` sector tear at 1536 B in copy A of the bootstrap record | `stage=meta event=loaded seq=1 epoch=1 copy=A state=STABLE attempts=0 default=A candidate=- last_good=A pending_floor=0` and `stage=meta event=copy_torn copy=B crc_stored=0x00000000 detail="using copy A seq=1 attempts_used=0" reason=absent` — copy A loaded as valid, a kernel booted | FAIL: no `E_AB_CORRUPT`, no `copy A crc fail, copy B absent`; the injected tear left copy A valid |
| W0 (b) | real cut between copy A and copy B of the bootstrap (0x02) | `stage=meta event=loaded seq=1 epoch=1 copy=A state=STABLE attempts=0 default=A ...` and `stage=meta event=copy_torn copy=B ... reason=absent` | Cut PASS (VM cut at the boundary, `stage=bootstrap event=copy_written copy=A` in the cut log). Boot continued from copy A as §10 requires; the harness's literals `seq=1 copy=A` and `detail="copy B absent"` do not match the loader's printed field order/wording, so its two asserts are FAIL |
| W1 (a) | `[SIMULAT]` sector tear at 2048 B in the target copy of the candidate commit | `stage=meta event=loaded seq=41 epoch=1 copy=B state=CANDIDATE_READY attempts=0 default=A candidate=B ...` and `stage=meta event=both_copies_valid copy=B detail="both copies valid, newest (epoch,seq) wins"` | FAIL: no `copy_torn`; the new record was read as valid, so the tear did not take |
| W1 (b) | real cut after `Flush`, before the read-back (0x91) | `stage=meta event=loaded seq=41 epoch=1 copy=B state=CANDIDATE_READY attempts=0 default=A candidate=B last_good=A pending_floor=0` | PASS (cut at the boundary; state as read from media, kernel booted) |
| W2 (a) | `[SIMULAT]` sector tear at 1024 B in the target copy of attempt 1 | `stage=meta event=loaded seq=42 epoch=1 copy=B state=CANDIDATE_TRYING attempts=1 ...`, `stage=meta event=both_copies_valid copy=B ...`, `stage=attempt event=consumed slot=B attempts_used=2 of=3 nonce=000000000000002b` | FAIL: no `copy_torn`, no `not_consumed`; the attempt was consumed, not lost |
| W2 (b) | real cut after the attempt commit, before handoff (0x92) | Cut log: `stage=commit event=begin step=W2 seq=42 target=B`, `event=flushed`, `event=verified`. Next boot's log carries no `[ARGUS-AB]` line at all | FAIL: the expected `stage=attempt event=consumed slot=B attempts_used=2 of=3` never appeared |
| W3 (a) | `[SIMULAT]` sector tear at 1024 B in the target copy of attempt 2 | `stage=meta event=loaded seq=43 epoch=1 copy=B state=CANDIDATE_TRYING attempts=2 ...`, `both_copies_valid copy=B ...`, `stage=attempt event=consumed slot=B attempts_used=3 of=3 nonce=000000000000002c` | FAIL: no `copy_torn`; the tear did not take and attempt 3 was consumed |
| W3 (b) | real cut after the attempt commit, before handoff (0x93) | `stage=attempt event=consumed slot=B attempts_used=3 of=3 nonce=000000000000002c` | PASS |
| W4 | real cut after the third attempt commit, before handoff (0x94) | `stage=rollback event=exhausted slot=B attempts_used=3 target=A` | PASS: rollback, not a fourth attempt |
| W5 (a) | `[SIMULAT]` sector tear in the target copy of the rollback commit | `stage=meta event=loaded seq=45 epoch=1 copy=B state=ROLLBACK attempts=0 ...`, `stage=rollback event=confirmed detail="rollback already durable, the stable slot boots" slot=A` | FAIL: no `rollback event=retry` and no second `exhausted`; the rollback record was read as already durable |
| W5 (b) | real cut after the rollback commit and its log line (0x75) | Cut log: `to=ROLLBACK trigger=exhausted` present. Next boot's log carries no `[ARGUS-AB]` line | FAIL: no `stage=rollback event=confirmed` and no `stage=handoff event=jump` |
| W6 (a) | `[SIMULAT]` sector tear in the target copy of the promotion commit | Next boot's log carries no `[ARGUS-AB]` line | FAIL: neither `stage=promote event=retry` nor `event=ok` appeared |
| W6 (b) | real cut after the promotion commit and its log line (0x76) | Cut log: `stage=promote event=ok from=A to=B security_version=2 pending_floor=2 seq=43`. Next boot's log carries no `[ARGUS-AB]` line | FAIL: neither `state=STABLE default=B` nor `stage=floor event=raised` appeared |
| W7 (a) | real cut between the two floor copies (0x18) | Cut log: `stage=floor event=raised from=1 to=2 trigger=pending_floor copy=1` followed by `stage=commit event=begin step=W8 ...` — the cut landed after the floor was fully raised. Next boot's log carries no `[ARGUS-AB]` floor line | FAIL: the §10 line `stage=floor event=pending retry=1 detail="floor copy 1 written, copy 2 not"` was **not** produced |
| W7 (b) | `[SIMULAT]` sector tear at 512 B in floor copy 2 | `stage=meta event=loaded seq=43 epoch=1 copy=A state=STABLE ... pending_floor=2`, `stage=floor event=already_raised floor=2 pending=2 detail="clearing pending"`, `stage=floor event=pending_cleared seq=44 floor=2` | FAIL: no `stage=floor event=raised from=1 to=2 trigger=pending_floor copy=1`; the floor was already at 2 |
| W8 (a) | `[SIMULAT]` sector tear in the target copy of the pending_floor clear | `stage=meta event=loaded seq=44 epoch=1 copy=B state=STABLE ... pending_floor=0`, `stage=meta event=both_copies_valid copy=B ...` | FAIL: no `stage=floor event=already_raised floor=2 pending=2`; the clear had taken |
| W8 (b) | real cut after the journal clear and its log line (0x79) | `stage=meta event=loaded seq=44 epoch=1 copy=B state=STABLE attempts=0 default=B candidate=- last_good=B pending_floor=0` | PASS: `pending_floor=0` and a normal boot |

**W7a — observed, and it deviates from §10.** §10 says a cut between the two
floor copies leaves copy 1 written and copy 2 not, and the next boot must print
`stage=floor event=pending retry=1 detail="floor copy 1 written, copy 2 not"`.
That line was **not** observed. What the run printed instead, in the cut log at
the `0x18` boundary, was
`stage=floor event=raised from=1 to=2 trigger=pending_floor copy=1` followed
immediately by `stage=commit event=begin step=W8 seq=44 target=B` — i.e. the cut
landed after both floor copies were written, and the next boot printed no floor
line at all. So W7a is recorded as the deviation, not as a pass.

## What the run establishes, and what it does not

- The real-cut rows that reached their step (W0b, W1b, W3b, W4, W5b, W6b, W8b)
  show the `quit` landing on the announced port value and the commit lines on the
  wire. Where a next boot printed nothing (W2b, W5b, W6b, W7a) the row failed
  its assertion and is recorded that way.
- Every `[SIMULAT]` row failed for the same reason: the injected sector tear did
  not produce a torn copy. The next boot read the new record as valid
  (`event=both_copies_valid`), so none of the torn-copy recovery paths were
  exercised. The tear injection (`tests/ab-meta.py --tear`), not the loader, is
  what these rows currently show as broken.
- No row is reported as passing on a line that was not printed.

## A/B format suite (`tests/ab-tests.sh`) — run, real output

Full log: `artifacts/phase1/ab-tests.log` (verbatim, ANSI stripped by the reader).
Image: built by `./build.sh` at 11:46, `security_version=2`.

| Test | Verdict | Serial line that proves it |
|---|---|---|
| T01 | PASS | `[ARGUS-AB] stage=meta event=loaded seq=1 epoch=1 copy=A state=STABLE ...` |
| T02 | PASS | `[ARGUS-AB] stage=meta event=copy_torn copy=B crc_stored=0x00000000 detail="using copy A seq=7 attempts_used=0" reason=crc fail` |
| T03 | PASS | `[ARGUS-AB] stage=meta event=corrupt detail="copy A crc fail, copy B crc fail" code=E_AB_CORRUPT` |
| T04 | PASS | `[ARGUS-AB] stage=bootstrap event=ok seq=1 copies=2 state=STABLE default=A` |
| T05 | PASS | `[ARGUS-AB] stage=meta event=version detail="both copies carry an unsupported fmt_version" code=E_AB_VERSION` |
| T06 | PASS | `[ARGUS-AB] stage=meta event=seq_equal detail="both copies valid with the same (epoch, seq)" code=E_AB_SEQ` |
| T07 | PASS | `[ARGUS-AB] stage=meta event=corrupt ... code=E_AB_CORRUPT` (exit status 1, no kernel loaded) |
| T08 | PASS | `[ARGUS-AB] stage=meta event=corrupt detail="copy A valid, copy B valid" code=E_AB_CORRUPT` — `attempts_used=4` refused with `E_AB_CORRUPT`, recovery, exit status 1, no kernel |

`AB.META format and read rules (T01-T08): PASSED`, `AB_RC=0`.

## Blocker found and fixed before this matrix could be filled

The first run of the A/B suite failed T01 with
`stage=meta event=seq_equal ... code=E_AB_SEQ` on a perfectly valid record.
Cause: `bootstrap` (§4.5) writes the *same* record into both copies, and
`read_two` (§2.4.5) refused any two copies with equal `(epoch, seq)` — including
its own bootstrap output.

Fix: `security/src/abmeta.rs` accepts two **byte-identical** copies at equal
`(epoch, seq)` (reporting copy A) and still refuses `E_AB_SEQ` when the two
records differ; `spec/boot-ab-v1.md` §2.4.5 states the exception. Unit tests:
`cargo test -p argus-security` → 47 passed.
