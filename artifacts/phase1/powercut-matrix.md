# Power-cut matrix — `spec/boot-ab-v1.md` §10

**Status: NOT FILLED — the rows were not run.** This file exists so the gap is
on the record instead of being inferred from a test that never ran. Every row
below is marked `NOT RUN`; nothing in this file is a prediction of what the
loader would print.

Reason: the run did not reach `tests/powercut-tests.sh`. The time went into the
A/B format suite (`tests/ab-tests.sh`), which found a real defect on its first
run and had to be fixed and re-run before the matrix could mean anything — see
"Blocker found and fixed" below. When the budget ran out the power-cut suite had
not been started.

## Rows

| Step | Injected fault | Next boot | Verdict |
|---|---|---|---|
| W0 (a) | `[SIMULAT]` sector tear at 1536 B in copy A of the bootstrap record | — | NOT RUN |
| W0 (b) | real cut between copy A and copy B of the bootstrap (port 0xF4 = 0x02) | — | NOT RUN |
| W1 (a) | `[SIMULAT]` sector tear at 2048 B in the target copy of the candidate commit | — | NOT RUN |
| W1 (b) | real cut after `Flush`, before the read-back (0x91) | — | NOT RUN |
| W2 (a) | `[SIMULAT]` sector tear at 1024 B in the target copy of attempt 1 | — | NOT RUN |
| W2 (b) | real cut after the attempt commit, before handoff (0x92) | — | NOT RUN |
| W3 (a) | `[SIMULAT]` sector tear at 1024 B in the target copy of attempt 2 | — | NOT RUN |
| W3 (b) | real cut after the attempt commit, before handoff (0x93) | — | NOT RUN |
| W4 | real cut after the third attempt commit, before handoff (0x94) | — | NOT RUN |
| W5 (a) | `[SIMULAT]` sector tear in the target copy of the rollback commit | — | NOT RUN |
| W5 (b) | real cut after the rollback commit and its log line (0x75) | — | NOT RUN |
| W6 (a) | `[SIMULAT]` sector tear in the target copy of the promotion commit | — | NOT RUN |
| W6 (b) | real cut after the promotion commit and its log line (0x76) | — | NOT RUN |
| W7 (a) | real cut between the two floor copies (0x18) | — | NOT RUN |
| W7 (b) | `[SIMULAT]` sector tear at 512 B in floor copy 2 | — | NOT RUN |
| W8 (a) | `[SIMULAT]` sector tear in the target copy of the pending_floor clear | — | NOT RUN |
| W8 (b) | real cut after the journal clear and its log line (0x79) | — | NOT RUN |

**W7a — deviation from §10 (to be recorded from the run, not guessed).** §10
says a cut between the two floor copies leaves copy 1 written and copy 2 not.
The harness asserts the line
`stage=floor event=pending retry=1 detail="floor copy 1 written, copy 2 not"`.
That line has **not** been observed: the row was not run. When it is run, the
row must quote what the next boot actually printed and, if it differs from §10,
be labelled as the deviation instead of as a pass.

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
| T08 | not observed | the suite was still on the T08 boot when the run was cut short |

T08 is **not** reported as passing. It is the only row of that suite left;
re-running `./tests/ab-tests.sh` finishes it in about a minute.

## Blocker found and fixed before this matrix could be filled

The first run of the suite failed T01 with
`stage=meta event=seq_equal ... code=E_AB_SEQ` on a perfectly valid record.
Cause: `bootstrap` (§4.5) writes the *same* record into both copies, and
`read_two` (§2.4.5) refused any two copies with equal `(epoch, seq)` — including
its own bootstrap output. A real device would therefore bootstrap on the first
boot and go to RECOVERY on the second, and every power-cut row would have
refused before reaching its injected fault.

Fix: `security/src/abmeta.rs` accepts two **byte-identical** copies at equal
`(epoch, seq)` (reporting copy A) and still refuses `E_AB_SEQ` when the two
records differ; `spec/boot-ab-v1.md` §2.4.5 states the exception. Unit tests:
`cargo test -p argus-security` → 47 passed. After the fix T01–T06 pass, above.
