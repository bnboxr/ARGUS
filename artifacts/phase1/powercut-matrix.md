# Power-cut matrix — `spec/boot-ab-v1.md` §10

Produced by `tests/powercut-tests.sh`. One row per write step. "real" rows cut
the VM with QMP `quit` on the byte the loader puts on port `0xF4` immediately
before the write; `[SIMULAT]` rows inject the sector tear offline, because QEMU
cannot stop inside a write. The serial line is quoted from the log of the boot
after the cut — the one that had to make sense of what was on the medium.

Rows W0–W8 cut before the handoff. Rows W10–W15 cover the other half: a cut
while the candidate kernel is running (the loader announces no port once the
kernel runs, so the cut lands on the kernel's own banner), and a corrupted
candidate kernel / manifest / ELF, a corrupted stable slot, both AB.META copies
invalid, and a cut during the rollback boot. Their serial logs are committed
under `artifacts/phase1/powercut-run/`.

## Ce se întâmplă la o pană de curent (în română)

- **Pană în timpul update-ului, înainte de predare (W0–W8).** Metadatele A/B au
  două copii, iar commit-ul scrie doar copia care nu e cea mai recentă. O pană
  pierde cel mult ultimul commit; copia bună rămâne, iar următorul boot
  pornește slotul stabil. Update-ul întrerupt nu strică pornirea.
- **Pană în timpul rulării candidatului (W10).** Încercarea e numărată durabil
  înainte de handoff. După pană, următorul boot citește contorul cu unul mai
  mare și mai încearcă; după a treia încercare epuizată candidatul e scos din
  metadate, starea devine ROLLBACK și bootează slotul stabil A. Nu există a
  patra încercare. (Observat: bootul de rollback are `boot_nonce=0`, deci
  kernelul stabil sare peste confirmare în acel boot — vezi W10 (c).)
- **Candidat corupt (W11 kernel, W12 manifest / ELF).** Loaderul refuză
  candidatul cu codul lui (`E_KERNEL_DIGEST`, `E_SIG_INVALID`, `E_MAGIC`), nu
  consumă nicio încercare, îl scoate din metadate (`E_AB_SLOT_INVALID`) și
  verifică apoi slotul stabil A, pe care îl bootează.
- **Slotul stabil corupt, fără candidat (W13).** Loaderul refuză cu
  `E_KERNEL_DIGEST` și se oprește pe ecranul de refuz. Nu bootează în tăcere
  slotul B.
- **Ambele copii AB.META invalide (W14).** Starea e necunoscută: `E_AB_CORRUPT`,
  niciun boot pe metadate ghicite, ecran de refuz. Recuperarea (T12–T15) nu e
  încă implementată, deci mașina se oprește acolo — comportamentul documentat al
  fazei, nu un boot.
- **Pană în bootul de rollback, înainte ca kernelul stabil să confirme (W15).**
  Starea de pe disc rămâne ROLLBACK; următorul boot o citește din nou și
  bootează tot slotul stabil A.

| Step | Injected fault | Next boot | Serial line that proves it |
|---|---|---|---|
| W0 (a) | [SIMULAT] sector tear at 128 B in copy A of the bootstrap record |  | `[ARGUS-AB] stage=meta event=corrupt detail="copy A crc fail, copy B absent" code=E_AB_CORRUPT path=\ARGUS\AB.META` |
| W0 (b) | real power cut between copy A and copy B of the bootstrap (port 0xF4 = 0x02) | state=STABLE pending_floor=0 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=meta event=loaded seq=1 copy=A detail="copy B absent" epoch=1 state=STABLE attempts=0 default=A candidate=- last_good=A pending_floor=0 path=\ARGUS\AB.META` |
| W1 (a) | [SIMULAT] sector tear at 128 B in the target copy of the candidate commit | state=STABLE pending_floor=0 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=meta event=loaded seq=40 copy=A epoch=1 state=STABLE attempts=0 default=A candidate=- last_good=A pending_floor=0 path=\ARGUS\AB.META` |
| W1 (b) | real power cut after Flush, before the read-back (port 0xF4 = 0x91) | state=CANDIDATE_READY pending_floor=0 state=CANDIDATE_READY attempts_used=0  | `[ARGUS-AB] stage=meta event=loaded seq=41 copy=B epoch=1 state=CANDIDATE_READY attempts=0 default=A candidate=B last_good=A pending_floor=0 path=\ARGUS\AB.META` |
| W2 (a) | [SIMULAT] sector tear at 128 B in the target copy of attempt 1 | state=CANDIDATE_READY pending_floor=0 state=CANDIDATE_READY attempts_used=0  | `[ARGUS-AB] stage=attempt event=not_consumed slot=B attempts_used=0 of=3 detail="attempt increment not durable, no handoff occurred"` |
| W2 (b) | real power cut after the attempt commit, before the handoff (port 0xF4 = 0x92) | state=CANDIDATE_TRYING pending_floor=0 state=CANDIDATE_TRYING attempts_used=1  | `[ARGUS-AB] stage=attempt event=consumed slot=B attempts_used=2 of=3 nonce=ed76224c7613bc60` |
| W3 (a) | [SIMULAT] sector tear at 128 B in the target copy of attempt 2 | state=CANDIDATE_TRYING pending_floor=0 attempts_used=1 state=CANDIDATE_TRYING  | `[ARGUS-AB] stage=meta event=copy_torn copy=B crc_stored=0x9ad37e2d detail="using copy A seq=42 attempts_used=1"` |
| W3 (b) | real power cut after the attempt commit, before the handoff (port 0xF4 = 0x93) | state=CANDIDATE_TRYING pending_floor=0 state=CANDIDATE_TRYING attempts_used=2  | `[ARGUS-AB] stage=attempt event=consumed slot=B attempts_used=3 of=3 nonce=d1c6bf0984a3d9a7` |
| W4 | real power cut after the third attempt commit, before the handoff (port 0xF4 = 0x94) | state=CANDIDATE_TRYING pending_floor=0 state=CANDIDATE_TRYING attempts_used=3  | `[ARGUS-AB] stage=rollback event=exhausted slot=B attempts_used=3 target=A` |
| W5 (a) | [SIMULAT] sector tear at 128 B in the target copy of the rollback commit | state=CANDIDATE_TRYING pending_floor=0 attempts_used=3 state=CANDIDATE_TRYING  | `[ARGUS-AB] stage=rollback event=exhausted slot=B attempts_used=3 target=A` |
| W5 (b) | real power cut after the rollback commit and its log line (port 0xF4 = 0x75) | state=ROLLBACK pending_floor=0 state=ROLLBACK attempts_used=0  | `[ARGUS-AB] stage=rollback event=confirmed detail="rollback already durable, the stable slot boots" slot=A` |
| W6 (a) | [SIMULAT] sector tear at 128 B in the target copy of the promotion commit | state=CANDIDATE_TRYING pending_floor=0 attempts_used=1 state=CANDIDATE_TRYING  | `[ARGUS-AB] stage=promote event=ok from=A to=B security_version=2 pending_floor=2 seq=43` |
| W6 (b) | real power cut after the promotion commit and its log line (port 0xF4 = 0x76) | state=STABLE pending_floor=2 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=floor event=raised from=1 to=2 trigger=pending_floor copy=1` |
| W7 (a) | real power cut between the two floor copies (port 0xF4 = 0x18) | state=STABLE pending_floor=2 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=floor event=already_raised floor=2 pending=2 detail="clearing pending"` |
| W7 (b) | [SIMULAT] sector tear at 16 B in floor copy 2 | state=STABLE pending_floor=2 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=floor event=raised from=1 to=2 trigger=pending_floor copy=1` |
| W8 (a) | [SIMULAT] sector tear at 128 B in the target copy of the pending_floor clear | state=STABLE pending_floor=2 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=floor event=already_raised floor=2 pending=2 detail="clearing pending"` |
| W8 (b) | real power cut after the journal clear and its log line (port 0xF4 = 0x79) | state=STABLE pending_floor=0 state=STABLE attempts_used=0  | `[ARGUS-AB] stage=meta event=loaded seq=44 copy=B epoch=1 state=STABLE attempts=0 default=B candidate=- last_good=B pending_floor=0 path=\ARGUS\AB.META` |
| W10 (a) | real power cut while the candidate kernel runs, attempt 1 (QMP quit on the kernel banner) | state=CANDIDATE_TRYING pending_floor=0 state=CANDIDATE_TRYING attempts_used=1  | `[ARGUS-AB] stage=meta event=state state=CANDIDATE_TRYING default=A candidate=B attempts_used=1 boot_nonce=127755454715558617 pending_floor=0` |
| W10 (b) | real power cut while the candidate kernel runs, attempt 2 (QMP quit on the kernel banner) | state=CANDIDATE_TRYING pending_floor=0 state=CANDIDATE_TRYING attempts_used=2  | `[ARGUS-AB] stage=meta event=state state=CANDIDATE_TRYING default=A candidate=B attempts_used=2 boot_nonce=11348758882727167469 pending_floor=0` |
| W10 (c) | real power cut while the candidate kernel runs, attempt 3 (QMP quit on the kernel banner) | state=CANDIDATE_TRYING pending_floor=0 state=CANDIDATE_TRYING attempts_used=3  | `[ARGUS-AB] stage=state event=transition from=CANDIDATE_TRYING to=ROLLBACK trigger=exhausted` |
| W11 | one byte flipped in the candidate kernel \ARGUS\SLOT\B\KERNEL.ELF | state=CANDIDATE_READY pending_floor=0 state=CANDIDATE_READY attempts_used=0  | `[ARGUS-AB] stage=state event=transition from=CANDIDATE_READY to=STABLE trigger=candidate_invalid code=E_KERNEL_DIGEST` |
| W12 (a) | candidate manifest \ARGUS\SLOT\B\ARGUS.MF signed by the wrong key (bad signature) | state=CANDIDATE_READY pending_floor=0 state=CANDIDATE_READY attempts_used=0  | `[ARGUS-AB] stage=state event=transition from=CANDIDATE_READY to=STABLE trigger=candidate_invalid code=E_SIG_INVALID` |
| W12 (b) | candidate kernel \ARGUS\SLOT\B\KERNEL.ELF is not an ELF (manifest re-signed over it) | state=CANDIDATE_READY pending_floor=0 state=CANDIDATE_READY attempts_used=0  | `[ARGUS-AB] stage=state event=transition from=CANDIDATE_READY to=STABLE trigger=candidate_invalid code=E_MAGIC` |
| W13 | one byte flipped in the stable kernel \ARGUS\SLOT\A\KERNEL.ELF, no candidate | state=STABLE pending_floor=0 state=STABLE attempts_used=0  | `[ARGUS-LOADER] stage=handoff result=REFUSED reason=security_policy stage=slot code=E_KERNEL_DIGEST` |
| W14 | both AB.META copies invalid (CRC fail in copy A and copy B) |  | `[ARGUS-LOADER] stage=handoff result=REFUSED reason=metadata_refused code=E_AB_CORRUPT` |
| W15 | real power cut during the rollback boot, on the stable kernel's banner before it confirms | state=ROLLBACK pending_floor=0 state=ROLLBACK attempts_used=0  | `[ARGUS-AB] stage=rollback event=confirmed detail="rollback already durable, the stable slot boots" slot=A` |
