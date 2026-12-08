# ARGUS — Model de încredere pentru boot, Faza I, felia 2
Spec for `argus-boot-security`. Status: working hypothesis of the team, not owner-ratified.

## 1. Lanțul de încredere, verigă cu verigă
Order: silicon → firmware ROM → DXE → BDS → `BOOTX64.EFI` → manifest/config → kernel ELF → `ExitBootServices` → BootInfo → kernel entry.

| # | Link | Who verifies | Status |
|---|---|---|---|
| L0 | CPU microcode + firmware ROM (Boot Guard / AMD PSB) | silicon, vendor-fused key | **cannot verify** — vendor root, never auditable by us |
| L1 | DXE drivers, incl. the storage driver serving the ESP | nothing | **assumed** — unsigned, unmeasured, not re-obtainable |
| L2 | `BOOTX64.EFI` | firmware against `db` — only if Secure Boot is on | verified, but by firmware we cannot audit |
| L3 | Boot manifest + boot config | loader (`argus-boot-security`) | **verified by us** |
| L4 | Kernel ELF, initrd | loader, via digest inside the signed manifest | **verified by us** |
| L5 | A/B metadata | loader: CRC32 only in Phase I | **integrity against corruption only** — no authenticity; the keyed MAC (K4, TPM-sealed) is Phase V and is not in the tree |
| L6 | BootInfo → kernel | nothing | **unauthenticated** — checksum catches corruption, not an adversary |
| L7 | Kernel entry → runtime | nothing (no DRTM in Phase I) | **cannot verify** on current hardware |

**Where the root actually is — three cases, no fourth:**
- *Secure Boot on, owner keys in `db`*: root = firmware verifying our key. We own the key, we do not own the verifier (BootHole/BlackLotus/PKfail). An assumption, not a guarantee.
- *Secure Boot off*: **there is no root.** Anyone with raw disk access replaces `BOOTX64.EFI`. No boot-integrity claim may be made in this configuration.
- *TPM measured boot*: root = PCR[0] plus stored expected values. It **detects**, does not prevent; with no policy consumer in Phase I it protects nothing yet.

**L1 is a trust-root fact, not a bug.** The loader obtains `SimpleFileSystem` and reads the ESP through it, but the storage driver underneath is a DXE driver it cannot obtain, verify or re-bind, so every byte it reads still arrives through firmware it cannot audit. Because L3/L4 signatures cover every byte the loader consumes, a hostile storage driver cannot substitute a kernel or manifest without the signing key — it can only deny service or serve a **valid but old** artifact. That is why anti-replay (§3) and the floor (§4) are load-bearing. Two residual holes: FAT metadata is unsigned (parsers must be length-hardened, never trust a size field before bounds-checking); the memory map handed to the loader is unverified, so the kernel **must** mark its own image and BootInfo reserved unconditionally instead of trusting `EfiConventionalMemory` claims.

**L6/L7.** BootInfo is not authenticated: a kernel that trusts it trusts the loader absolutely. Only a DRTM (TXT/SEV-SNP) changes this; out of Phase I.

## 2. Ce este semnat, exact
One rule: **the manifest is the only authoritative signature.** Per-artifact signatures are advisory.

| Artifact | Signed? | Key | Signed payload | Missing / wrong / expired / revoked |
|---|---|---|---|---|
| `BOOTX64.EFI` | yes, PE Authenticode | owner `db` key K1 | whole PE file | missing → firmware `Security Violation`, we never run; wrong/revoked → firmware refuses; expired → firmware rejects (RTC-dependent); **no anti-rollback** on the loader itself — detectable via PCR[4] in Phase V |
| Kernel ELF | optional detached, **advisory and never verified in Phase I**; authoritative via manifest digest | K2 — **no identity in Phase I**: no `key_id` for K2 anywhere, no verifier, no K2-signed artifact | whole file, length-prefixed | missing → OK if manifest digest matches; wrong → **nothing refuses it, because the detached signature is not checked**; `revoked → E_KEY_REVOKED` **retracted** — no code can produce that code (`boot-key-revocation-v1.md` §10.1) |
| Boot config | hash-only | — | `config_digest` in manifest | mismatch → `E_CONFIG_DIGEST`, boot stops, recovery offered |
| Boot manifest | **yes** | K3 | §3 fields incl. config + kernel digests, slot, versions | missing → `E_MANIFEST_ABSENT`; wrong → `E_SIG_INVALID`; revoked → `E_KEY_REVOKED` |
| A/B metadata | **no** — CRC32 only in Phase I | — (K4 reserved, TPM-sealed, Phase V) | — | CRC fail → the other copy is used; both copies invalid → `E_AB_CORRUPT` → recovery, never a guessed record. Anyone who can write the ESP can rewrite it: the consequence is denial of service or promotion of a candidate that already passes signature + digest + floor, never an unverified image and never a drop below the floor |

**No time-based expiry on the manifest [decizie propusă]** — the loader cannot trust the RTC (unset on a fresh machine, settable pre-boot), so `not_after` would be a bypass. Key ageing is handled by the version floor. **Revocation obeys the same rule:** an entry carries `effective_security_version`, a version, never a date — there is no `not_after` "for symmetry" (`boot-key-revocation-v1.md` §5).

**Algorithm, forced not chosen:** L2 is **RSA-2048 PKCS#1 v1.5 / SHA-256**, because firmware `db` verification overwhelmingly implements that and ECDSA P-256 is absent on a large share of real machines. L3/L4 reuse the same verifier rather than adding a second code path in a `no_std` loader. RSA-PSS and Ed25519 deferred to a second audited verifier.

## 3. Formatul manifestului și anti-replay
**`ARGUS.MF`**, little-endian, fixed layout, versioned; all digests SHA-256; `payload_digest` over every preceding field; signature over `payload_digest` only.

Fields: `magic "ARGUSMF\0"`, `fmt_version u32`, `flags u32`, `manifest_version u64`, `slot u8`, `slot_generation u64`, `security_version u64`, `kernel_digest[32]`, `kernel_len u64`, `initrd_digest[32]`, `config_digest[32]`, `config_len u64`, `min_loader_version u32`, `key_id[16]`, `issued_counter u64`, `payload_digest[32]`, `sig_alg u16`, `sig_len u16`, `signature[256]`.

**Anti-replay** by content binding: `slot` compared against the slot actually booting (a manifest signed for B is structurally invalid for A); `security_version` compared against the monotonic floor, refused below it (`E_MANIFEST_ROLLBACK`) however valid the signature; `slot_generation` catches same-version-different-image swaps. No machine binding in Phase I [decizie propusă] — it would break recovery media. **The consequence, declared:** the signed revocation list is a portable token — one signed for this machine, copied to another, stops boots whose images are signed with the revoked key, and the refusal persists after the image is restored (`boot-key-revocation-v1.md` §9.4).

## 4. Anti-rollback vs rollback de disponibilitate
Opposites; never share state.

**Protecție anti-rollback (securitate).** One monotonically increasing number: `security_version_floor`. **Location in Phase I: the file `\ARGUS\FLOOR` on the ESP (`security.rs:81`), two copies with CRC32** — protection against corruption, not against forgery: anyone with disk access can lower it, and no claim to the contrary is made. The authoritative home, a TPM NV index, is **Phase V** and does not exist in the tree; a firmware variable mirror is not used either, because a firmware variable can be restored from a flash dump exactly as a file can. Rule: **the floor rises only after the new slot has booted and confirmed once, through a record written by the kernel** — never at install, never at handoff, never on the loader's own pre-handoff marker (`boot-ab-v1.md` §8, direction 2; `boot-confirm-v1.md` §5). Power loss mid-write in Phase I: the second copy survives and `pending_floor` in `AB.META` makes the raise recoverable; per-index atomicity is a TPM property and arrives with Phase V. **What "written by the kernel" proves today, exactly (2026-12-08).** The rule is now true in code: the pre-handoff marker is out of the boot path and `commit_boot_state` raises nothing (`security.rs:626-636`, verified at `6bd2150`), promotion T5/T6/T9 is in the product build (`9fe026e`). But acceptance is eight comparisons (`confirm.rs:320-346`), and every field they compare comes from `AB.META` — unsigned, CRC32 only — or from the public manifest: `slot`, `ab_epoch`, `ab_seq`, `boot_nonce`, `security_version`, `slot_generation`, `kernel_digest`, `milestone`. Anyone who can write the ESP can rewrite `AB.META` to match an old confirmation and manufacture a promotion, and therefore a floor rise, without any kernel having booted (audit `8fb7870d`). The floor is a record of **who wrote last**, not of **what ran**, until it moves into TPM NV in Phase V; nothing in this document leans on "a kernel confirmed" as a guarantee before then. Cost of the rule: between install and first confirmation, an attacker with disk access can restore the immediately previous version. Accepted, because "raise before activation" produces exactly the false-safety failure.

**Rollback de disponibilitate.** Keeps `tries_remaining`, `confirmed`, `last_good_slot`, `slot_generation`, `epoch` in two copies of `\ARGUS\AB.META` 4096 B apart, each with sequence number + CRC32; write B then A, read the valid copy with the highest sequence. Torn write → CRC fails → other copy used.

**Coliziunea, explicit:** availability rollback may select a slot only if `security_version(slot) >= floor`. If the availability target is below the floor, the rollback is refused and the system enters recovery. Availability wins only inside the floor.

**Text utilizator.** Disponibilitate: „Pornirea nu a fost confirmată. Se revine la versiunea anterioară (slot A, versiunea X). Datele nu sunt afectate." Securitate: „Imaginea instalată este mai veche decât versiunea minimă de securitate. Pornirea este blocată."

**False-safety failure — the answer.** floor = 11, both slots < 11. The rule that makes it impossible by construction: **the floor does not apply to the recovery image.** `\ARGUS\RECOVERY\` is signed with K5 and carries `security_version = 0`; the boot manager selects it automatically when no slot passes floor or tries. Recovery offers (a) restore to an image ≥ floor if one exists on media; (b) **floor reset** via an `op=SET_FLOOR` manifest signed with K5. Honest limit: if K5 is also lost, the device is not recoverable through K5 — the K1 authorisation below is then the only way out. **The recovery image is subject to revocation like any other artifact:** an active `KEYREV.MF` entry for K5 makes `\ARGUS\RECOVERY\` unavailable exactly as if K5 had been deleted at enrolment (`recovery_key = none`), and the K1 authorisation is then the only way out (`boot-key-revocation-v1.md` §6, §9).

**Physical presence — reformulated honestly (2026-12-06).** The earlier wording "permitted only with physical presence" was too strong for Phase I. ARGUS cannot implement real physical presence on a generic PC: there is no hardware presence signal to read. What `op=SET_FLOOR` requires is a prompt on screen, which means exactly "a person at the console" — nothing more, and it is documented as such. It is a guard against an accidental floor reset, not a security boundary against someone who is already at the machine with disk access. Real presence stays out of Phase I; if it is ever claimed, it needs hardware that proves it.

**Owner decision, 2026-12-06 — two ways out, not one** (`spec/DECISION-anti-rollback-escape.md`):

1. **K5 recovery stays the normal path** — the paragraph above, unchanged.
2. **A K1-signed downgrade authorisation is the safety net**, for the configuration where K5 was deleted at enrolment (option C above, which is the default on the owner's own machine). Without it, "the owner deleted K5" becomes "the owner's machine is no longer recoverable". K1 does not weaken the model: K1 is the `db` key that signs `BOOTX64.EFI`, so whoever holds K1 can already replace the loader and ignore the floor entirely. Authorising downgrades with K1 gives an attacker nothing they do not already have.
3. **Mandatory constraints on that authorisation.** It is bound to three values: `slot_generation`, the target `security_version`, and a **single-use nonce** consumed on first use. Without them it is a permanent token, copyable to any machine — one leak lowers the floor forever, everywhere. There is no machine binding (per §3), so the single-use nonce is not optional. Verification reuses the existing RSA-2048 PKCS#1 v1.5 / SHA-256 verifier; **the loader does not have K1's public key compiled today**, so this adds a second verification path in `no_std` code and a new artifact type. Every use is logged on serial: key, target `security_version`, nonce, slot.
4. **What neither path is.** Neither is a guarantee against an attacker with physical access to the disk in Phase I; the file floor falls to them regardless. They are a guarantee against an accidental or naive downgrade, and a recovery route for the owner. The real security gain comes in Phase V, when the floor moves into TPM NV.

## 5. Gestionarea cheilor — decizie pentru proprietar
Keys: K1 `db`, K2 kernel, K3 manifest, K4 A/B MAC (sealed in TPM — **reserved, Phase V; no MAC exists in Phase I**), K5 recovery. Absolute rule: **private keys never touch the ARGUS machine**; signing happens on an offline host, the loader sees public keys only.

| Option | Real cost |
|---|---|
| **A. Rădăcină la utilizator** | A lost key = no updates, no recovery, no floor reset; every device is its own support case; bricked without a K5 backup. Honest: any code that can enrol keys into `db` can enrol an attacker's key — enrolment must be mediated by firmware or K5, never by the loader. |
| **B. Rădăcină la ARGUS** | One secret for the whole fleet; one leak compromises every machine. Contradicts "controlul aparține utilizatorului". |
| **C. Hibrid** | User owns K1–K3; ARGUS owns only K5. Honest: K5 signs pre-boot code, so it is nearly as strong as the root — hybrid narrows, does not eliminate the risk. |

**Recommendation: C, with K5 removable by the owner at enrolment** (`recovery_key = none`), at the price of losing fleet-level recoverability. Rotation: **"added" is not a runtime operation** — the new key enters compiled in a new loader signed with K1, and the old key leaves the build only after the floor has reached its `effective_security_version`. Revocation: `KEYREV.MF`, and **"the new root" is retracted** because it was never defined and is wrong in principle — authority flows strictly down: K1 may revoke {K3, K5}, K3 may revoke {K5}, K5 revokes nothing, nobody revokes K1 (`boot-key-revocation-v1.md` §3). Physical-presence recovery: K5 on removable media + re-enrolment from firmware setup, documented in Romanian.

**[DECIZIE PROPRIETAR — 2026-11-08: varianta C, hibrid.]** Utilizatorul deține K1 (`db`), K2 (kernel) și K3 (manifest); ARGUS deține doar K5 (recovery), pe care proprietarul o poate elimina la înrolare (`recovery_key = none`), acceptând pierderea recuperării la nivel de flotă. Ce intră în cod:
- Codul de înrolare trebuie să permită explicit ștergerea K5 și să documenteze ce se pierde.
- Cheile private nu ajung niciodată pe mașina ARGUS; semnarea se face pe host offline.
- Până la implementarea înrolării, build-ul folosește chei de test marcate ca atare; nu sunt rădăcină de încredere și nu se prezintă ca atare.
- Recovery media funcționează cu K5 pe mediu removibil plus re-înrolare din setup-ul firmware, documentat în română. **Re-înrolarea este muncă în `db`, a proprietarului, în afara codului ARGUS** — nicio afirmație că ARGUS ar face-o.

## 6. Testabil în QEMU vs doar pe hardware real
| Mecanism | Test QEMU | Necesită hardware real |
|---|---|---|
| Semnătura loaderului (L2) | `OVMF_CODE_4M.secboot.fd` + VARS, `sbsign` cert in `db` | real firmware X.509 behaviour, PK/KEK updates, expired certs |
| Manifest: missing/wrong/slot/version-below-floor | pure software, named codes | — |
| Anti-replay | logic yes, floor in a file | **floor storage in TPM NV and its atomicity** |
| Availability rollback, torn write, both copies corrupt | yes (`system_reset` at a marker) | — |
| Try exhaustion, unconfirmed slot | yes | — |
| Recovery + floor reset (K5) | yes, with a test K5 | nothing real to test — see below |
| Key revocation: valid / invalid / active / pending list | logic yes, in QEMU, with test keys — **no code yet** (`boot-key-revocation-v1.md` §11) | **monotonic `rev_seq` counter in TPM NV** — Phase V |
| K1-signed downgrade authorisation | logic yes, with a test K1 — **no code yet** | real `db` behaviour of a real firmware |
| Measured boot (PCR[4]), sealing, A/B MAC (K4) | nothing in the tree — Phase V | **yes** — firmware-performed measurement |
| Silicon root (Boot Guard/PSB) | no | never, by anyone outside the vendor |
| Real power loss on TPM NV | no | yes, power-cut rig |

**The old blocker is gone — state, not a promise (2026-12-06).** This section used to say that no test here could run until the loader reached `elf-validate`, because on this OVMF it had no read access to the volume. That is no longer true and is retracted: the loader gets `SimpleFileSystem` on this firmware and reads and writes the ESP — `\ARGUS\AB.META`, `\ARGUS\FLOOR` and `\ARGUS\CONFIRM` are read on every boot, and the boot suites run in QEMU, plain and with Secure Boot, with committed serial logs. What is **still** not testable, and is therefore not claimed: TPM NV storage and its atomicity (no code, Phase V), the A/B MAC (no code), the K1 downgrade authorisation (no code), and real physical presence (there is no hardware presence signal on a generic PC, in QEMU or on the owner's laptop).

**Gate limit (owner decision, 2026-12-06 — `DECISION-phase-i-gate.md`):** QEMU/OVMF is not real firmware. What passes in QEMU is reported as „dovedit în QEMU", never as „merge pe PC-ul proprietarului"; memory map, GOP mapping, DXE driver order and `ExitBootServices` behaviour differ on real hardware, and the hardware test is deferred to the final phase.

**Reporting rule:** any mechanism proven only with `swtpm` or a software shim is reported as „implementat, netestat pe hardware" — never „validat", per §13 of the contract.
