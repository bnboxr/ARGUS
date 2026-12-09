# Power-cut matrix — `spec/boot-ab-v1.md` §10

Produced by `tests/powercut-tests.sh`. One row per write step. "real" rows cut
the VM with QMP `quit` on the byte the loader puts on port `0xF4` immediately
before the write; `[SIMULAT]` rows inject the sector tear offline, because QEMU
cannot stop inside a write. The serial line is quoted from the log of the boot
after the cut — the one that had to make sense of what was on the medium.

| Step | Injected fault | Next boot | Serial line that proves it |
|---|---|---|---|
| W0 (a) | [SIMULAT] sector tear at 128 B in copy A of the bootstrap record |  | `[ARGUS-AB] stage=meta event=corrupt detail="copy A crc fail, copy B absent" code=E_AB_CORRUPT path=\ARGUS\AB.META` |
| W0 (b) | real power cut between copy A and copy B of the bootstrap (port 0xF4 = 0x02) | state=STABLE pending_floor=0 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=meta event=loaded seq=1 copy=A detail="copy B absent" epoch=1 state=STABLE attempts=0 default=A candidate=- last_good=A pending_floor=0 path=\ARGUS\AB.META` |
| W1 (a) | [SIMULAT] sector tear at 128 B in the target copy of the candidate commit | state=STABLE pending_floor=0 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=meta event=loaded seq=40 copy=A epoch=1 state=STABLE attempts=0 default=A candidate=- last_good=A pending_floor=0 path=\ARGUS\AB.META` |
| W1 (b) | real power cut after Flush, before the read-back (port 0xF4 = 0x91) | state=CANDIDATE_READY pending_floor=0 state=CANDIDATE_READY attempts_used=0  | `[ARGUS-AB] stage=meta event=loaded seq=41 copy=B epoch=1 state=CANDIDATE_READY attempts=0 default=A candidate=B last_good=A pending_floor=0 path=\ARGUS\AB.META` |
| W2 (a) | [SIMULAT] sector tear at 128 B in the target copy of attempt 1 | state=CANDIDATE_READY pending_floor=0 state=CANDIDATE_READY attempts_used=0  | `[ARGUS-AB] stage=attempt event=not_consumed slot=B attempts_used=0 of=3 detail="attempt increment not durable, no handoff occurred"` |
| W2 (b) | real power cut after the attempt commit, before the handoff (port 0xF4 = 0x92) | state=CANDIDATE_TRYING pending_floor=0 state=CANDIDATE_TRYING attempts_used=1  | `[ARGUS-AB] stage=attempt event=consumed slot=B attempts_used=2 of=3 nonce=a87ae26d04bfa1f6` |
| W3 (a) | [SIMULAT] sector tear at 128 B in the target copy of attempt 2 | state=CANDIDATE_TRYING pending_floor=0 attempts_used=1 state=CANDIDATE_TRYING  | `[ARGUS-AB] stage=meta event=copy_torn copy=B crc_stored=0x9ad37e2d detail="using copy A seq=42 attempts_used=1"` |
| W3 (b) | real power cut after the attempt commit, before the handoff (port 0xF4 = 0x93) | state=CANDIDATE_TRYING pending_floor=0 state=CANDIDATE_TRYING attempts_used=2  | `[ARGUS-AB] stage=attempt event=consumed slot=B attempts_used=3 of=3 nonce=fd9af7d4c7e20ed1` |
| W4 | real power cut after the third attempt commit, before the handoff (port 0xF4 = 0x94) | state=CANDIDATE_TRYING pending_floor=0 state=CANDIDATE_TRYING attempts_used=3  | `[ARGUS-AB] stage=rollback event=exhausted slot=B attempts_used=3 target=A` |
| W5 (a) | [SIMULAT] sector tear at 128 B in the target copy of the rollback commit | state=CANDIDATE_TRYING pending_floor=0 attempts_used=3 state=CANDIDATE_TRYING  | `[ARGUS-AB] stage=rollback event=exhausted slot=B attempts_used=3 target=A` |
| W5 (b) | real power cut after the rollback commit and its log line (port 0xF4 = 0x75) | state=ROLLBACK pending_floor=0 state=ROLLBACK attempts_used=0  | `[ARGUS-AB] stage=rollback event=confirmed detail="rollback already durable, the stable slot boots" slot=A` |
| W6 (a) | [SIMULAT] sector tear at 128 B in the target copy of the promotion commit | state=CANDIDATE_TRYING pending_floor=0 attempts_used=1 state=CANDIDATE_TRYING  | `[ARGUS-AB] stage=promote event=ok from=A to=B security_version=2 pending_floor=2 seq=43` |
| W6 (b) | real power cut after the promotion commit and its log line (port 0xF4 = 0x76) | state=STABLE pending_floor=2 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=floor event=raised from=1 to=2 trigger=pending_floor copy=1` |
| W7 (a) | real power cut between the two floor copies (port 0xF4 = 0x18) | state=STABLE pending_floor=2 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=floor event=already_raised floor=2 pending=2 detail="clearing pending"` |
| W7 (b) | [SIMULAT] sector tear at 16 B in floor copy 2 | state=STABLE pending_floor=2 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=floor event=raised from=1 to=2 trigger=pending_floor copy=1` |
| W8 (a) | [SIMULAT] sector tear at 128 B in the target copy of the pending_floor clear | state=STABLE pending_floor=2 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=floor event=already_raised floor=2 pending=2 detail="clearing pending"` |
| W8 (b) | real power cut after the journal clear and its log line (port 0xF4 = 0x79) | state=STABLE pending_floor=0 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=meta event=loaded seq=44 copy=B epoch=1 state=STABLE attempts=0 default=B candidate=- last_good=B pending_floor=0 path=\ARGUS\AB.META` |
