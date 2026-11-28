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
| L5 | A/B metadata | loader: CRC32 + keyed MAC with a TPM-sealed key | integrity yes, authenticity partial |
| L6 | BootInfo → kernel | nothing | **unauthenticated** — checksum catches corruption, not an adversary |
| L7 | Kernel entry → runtime | nothing (no DRTM in Phase I) | **cannot verify** on current hardware |

**Where the root actually is — three cases, no fourth:**
- *Secure Boot on, owner keys in `db`*: root = firmware verifying our key. We own the key, we do not own the verifier (BootHole/BlackLotus/PKfail). An assumption, not a guarantee.
- *Secure Boot off*: **there is no root.** Anyone with raw disk access replaces `BOOTX64.EFI`. No boot-integrity claim may be made in this configuration.
- *TPM measured boot*: root = PCR[0] plus stored expected values. It **detects**, does not prevent; with no policy consumer in Phase I it protects nothing yet.

**L1 is a trust-root fact, not a bug.** On this OVMF the loader gets no `SimpleFileSystem` and no `BlockIo`, so every byte it reads arrives through a firmware driver it cannot obtain, verify or re-bind. Because L3/L4 signatures cover every byte the loader consumes, a hostile storage driver cannot substitute a kernel or manifest without the signing key — it can only deny service or serve a **valid but old** artifact. That is why anti-replay (§3) and the floor (§4) are load-bearing. Two residual holes: FAT metadata is unsigned (parsers must be length-hardened, never trust a size field before bounds-checking); the memory map handed to the loader is unverified, so the kernel **must** mark its own image and BootInfo reserved unconditionally instead of trusting `EfiConventionalMemory` claims.

**L6/L7.** BootInfo is not authenticated: a kernel that trusts it trusts the loader absolutely. Only a DRTM (TXT/SEV-SNP) changes this; out of Phase I.

## 2. Ce este semnat, exact
One rule: **the manifest is the only authoritative signature.** Per-artifact signatures are advisory.

| Artifact | Signed? | Key | Signed payload | Missing / wrong / expired / revoked |
|---|---|---|---|---|
| `BOOTX64.EFI` | yes, PE Authenticode | owner `db` key K1 | whole PE file | missing → firmware `Security Violation`, we never run; wrong/revoked → firmware refuses; expired → firmware rejects (RTC-dependent); **no anti-rollback** on the loader itself — detectable via PCR[4] in Phase V |
| Kernel ELF | optional detached; authoritative via manifest digest | K2 | whole file, length-prefixed | missing → OK if manifest digest matches; wrong → `E_SIG_INVALID`; revoked → `E_KEY_REVOKED` |
| Boot config | hash-only | — | `config_digest` in manifest | mismatch → `E_CONFIG_DIGEST`, boot stops, recovery offered |
| Boot manifest | **yes** | K3 | §3 fields incl. config + kernel digests, slot, versions | missing → `E_MANIFEST_ABSENT`; wrong → `E_SIG_INVALID`; revoked → `E_KEY_REVOKED` |
| A/B metadata | hash + MAC only | K4, sealed in TPM NV | mutable fields | CRC fail → other copy; both fail → last-good slot from signed record |

**No time-based expiry on the manifest [decizie propusă]** — the loader cannot trust the RTC (unset on a fresh machine, settable pre-boot), so `not_after` would be a bypass. Key ageing is handled by the version floor.

**Algorithm, forced not chosen:** L2 is **RSA-2048 PKCS#1 v1.5 / SHA-256**, because firmware `db` verification overwhelmingly implements that and ECDSA P-256 is absent on a large share of real machines. L3/L4 reuse the same verifier rather than adding a second code path in a `no_std` loader. RSA-PSS and Ed25519 deferred to a second audited verifier.

## 3. Formatul manifestului și anti-replay
**`ARGUS.MF`**, little-endian, fixed layout, versioned; all digests SHA-256; `payload_digest` over every preceding field; signature over `payload_digest` only.

Fields: `magic "ARGUSMF\0"`, `fmt_version u32`, `flags u32`, `manifest_version u64`, `slot u8`, `slot_generation u64`, `security_version u64`, `kernel_digest[32]`, `kernel_len u64`, `initrd_digest[32]`, `config_digest[32]`, `config_len u64`, `min_loader_version u32`, `key_id[16]`, `issued_counter u64`, `payload_digest[32]`, `sig_alg u16`, `sig_len u16`, `signature[256]`.

**Anti-replay** by content binding: `slot` compared against the slot actually booting (a manifest signed for B is structurally invalid for A); `security_version` compared against the monotonic floor, refused below it (`E_MANIFEST_ROLLBACK`) however valid the signature; `slot_generation` catches same-version-different-image swaps. No machine binding in Phase I [decizie propusă] — it would break recovery media.

## 4. Anti-rollback vs rollback de disponibilitate
Opposites; never share state.

**Protecție anti-rollback (securitate).** One monotonically increasing number: `security_version_floor`. Location: TPM NV index (authoritative) + firmware variable `ArgusSecFloor` (mirror, reporting only — a firmware variable can be restored from a flash dump). Rule: **the floor rises only after the new slot has booted and confirmed once**, not at install. Power loss mid-write: TPM NV writes are atomic per index. Cost of the rule: between install and first confirmation, an attacker with disk access can restore the immediately previous version. Accepted, because "raise before activation" produces exactly the false-safety failure.

**Rollback de disponibilitate.** Keeps `tries_remaining`, `confirmed`, `last_good_slot`, `slot_generation`, `epoch` in two copies of `\ARGUS\AB.META` 4096 B apart, each with sequence number + CRC32; write B then A, read the valid copy with the highest sequence. Torn write → CRC fails → other copy used.

**Coliziunea, explicit:** availability rollback may select a slot only if `security_version(slot) >= floor`. If the availability target is below the floor, the rollback is refused and the system enters recovery. Availability wins only inside the floor.

**Text utilizator.** Disponibilitate: „Pornirea nu a fost confirmată. Se revine la versiunea anterioară (slot A, versiunea X). Datele nu sunt afectate." Securitate: „Imaginea instalată este mai veche decât versiunea minimă de securitate. Pornirea este blocată."

**False-safety failure — the answer.** floor = 11, both slots < 11. The rule that makes it impossible by construction: **the floor does not apply to the recovery image.** `\ARGUS\RECOVERY\` is signed with K5 and carries `security_version = 0`; the boot manager selects it automatically when no slot passes floor or tries. Recovery offers (a) restore to an image ≥ floor if one exists on media; (b) **floor reset** via an `op=SET_FLOOR` manifest signed with K5, permitted only with physical presence. Honest limit: if K5 is also lost, the device is not recoverable without out-of-band intervention. We do not promise "impossible to brick".

## 5. Gestionarea cheilor — decizie pentru proprietar
Keys: K1 `db`, K2 kernel, K3 manifest, K4 A/B MAC (sealed in TPM), K5 recovery. Absolute rule: **private keys never touch the ARGUS machine**; signing happens on an offline host, the loader sees public keys only.

| Option | Real cost |
|---|---|
| **A. Rădăcină la utilizator** | A lost key = no updates, no recovery, no floor reset; every device is its own support case; bricked without a K5 backup. Honest: any code that can enrol keys into `db` can enrol an attacker's key — enrolment must be mediated by firmware or K5, never by the loader. |
| **B. Rădăcină la ARGUS** | One secret for the whole fleet; one leak compromises every machine. Contradicts "controlul aparține utilizatorului". |
| **C. Hibrid** | User owns K1–K3; ARGUS owns only K5. Honest: K5 signs pre-boot code, so it is nearly as strong as the root — hybrid narrows, does not eliminate the risk. |

**Recommendation: C, with K5 removable by the owner at enrolment** (`recovery_key = none`), at the price of losing fleet-level recoverability. Rotation: new key added, old retired after a transition covered by the floor. Revocation: `KEYREV.MF` signed by the new root with `key_id` and effective `security_version`. Physical-presence recovery: K5 on removable media + re-enrolment from firmware setup, documented in Romanian.

**[DECIZIE PROPRIETAR — 2026-11-08: varianta C, hibrid.]** Utilizatorul deține K1 (`db`), K2 (kernel) și K3 (manifest); ARGUS deține doar K5 (recovery), pe care proprietarul o poate elimina la înrolare (`recovery_key = none`), acceptând pierderea recuperării la nivel de flotă. Ce intră în cod:
- Codul de înrolare trebuie să permită explicit ștergerea K5 și să documenteze ce se pierde.
- Cheile private nu ajung niciodată pe mașina ARGUS; semnarea se face pe host offline.
- Până la implementarea înrolării, build-ul folosește chei de test marcate ca atare; nu sunt rădăcină de încredere și nu se prezintă ca atare.
- Recovery media funcționează cu K5 pe mediu removibil plus re-înrolare din setup-ul firmware, documentat în română.

## 6. Testabil în QEMU vs doar pe hardware real
| Mecanism | Test QEMU | Necesită hardware real |
|---|---|---|
| Semnătura loaderului (L2) | `OVMF_CODE_4M.secboot.fd` + VARS, `sbsign` cert in `db` | real firmware X.509 behaviour, PK/KEK updates, expired certs |
| Manifest: missing/wrong/slot/version-below-floor | pure software, named codes | — |
| Anti-replay | logic yes, floor in a file | **floor storage in TPM NV and its atomicity** |
| Availability rollback, torn write, both copies corrupt | yes (`system_reset` at a marker) | — |
| Try exhaustion, unconfirmed slot | yes | — |
| Recovery + floor reset | yes, with a test K5 | real physical presence |
| Measured boot (PCR[4]), sealing, A/B MAC | `swtpm`: code only | **yes** — firmware-performed measurement |
| Silicon root (Boot Guard/PSB) | no | never, by anyone outside the vendor |
| Real power loss on TPM NV | no | yes, power-cut rig |

**Current blocker to report:** no test in this table can run until the loader reaches `elf-validate` — on this OVMF it has no read access to the volume. Slice 2 is written against a foundation that does not yet boot the kernel.

**Reporting rule:** any mechanism proven only with `swtpm` or a software shim is reported as „implementat, netestat pe hardware" — never „validat", per §13 of the contract.
