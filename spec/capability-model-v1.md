# ARGUS — Model de capabilități v1 (specificație pentru kernel, Faza II)

Author: security architect · 2026-11-08 · read-only specification, no code written.
Status: ipoteză de lucru a echipei, nu ratificată de proprietar. Închide riscul **A** din `claim-audit-v1.md`.

## 1. Reprezentarea handle-ului
Intrare în tabela de capabilități (kernel-only, 32 B): `obj_ptr:u64` (0 = slot liber), `obj_type:u32` (1=endpoint 2=frame 3=irq 4=task 5=reply 6=pool), `rights:u16`, `generation:u16` (incrementat la eliberarea slotului), `node_id:u32`, `revoke_parent:u32`, `refcount:u32`, `origin:u32` (0=BOOT, 1=DERIVED, 2=TRANSFERRED).

Valoarea dată userspace-ului: `u32 = (generation << 16) | slot`. Nu este pointer, nu conține adresă.

- `CAP_MAX = 65536` sloturi/proces; `DEPTH_MAX = 4`.
- Falsificare imposibilă prin construcție: handle-ul indexează doar tabela procesului apelant; kernelul validează `(pid, handle)` la fiecare syscall și respinge dacă `generation` nu corespunde.
- Fără spațiu global de handle-uri, fără `open_by_name`. Singura sursă de autoritate e tabela proprie.
- Moartea procesului: revocare tranzitivă a descendenților (inclusiv în alte procese), `refcount--`, `generation++`, slot zeroizat; mesajele IPC în curs care transportau handle-uri din tabela respectivă se aruncă integral.
- Kernelul nu expune niciodată: `obj_ptr`, `node_id`, `revoke_parent`, `refcount`, adrese fizice neacordate, tabelele altor procese, arborele de revocare.

## 2. Cele patru operații
Drepturi (`u16`): `READ, WRITE, EXEC, MAP, GRANT, DERIVE, REVOKE, DESTROY, SIGNAL, BIND_IRQ, SPAWN` (biții 11–15 rezervați, trebuie 0 altfel `E_RIGHTS_RESERVED`).

- **issue** — numai kernelul, în trei locuri: tabela statică de boot la `kmain`; cap de răspuns după `IPC_RECV`; `CAP_DERIVE` dintr-un cap existent. Eșec dacă se încalcă: autoritate ambientală / confused deputy.
- **attenuate** — `CAP_DERIVE(h, req)`: `new = req & h.rights`; dacă `req != new` → `E_RIGHTS_ESCALATION`, nu se creează nimic. Copilul primește `origin=DERIVED`, `revoke_parent=h.node_id`.
- **transfer** — numai prin `IPC_SEND`, numai cu bitul `GRANT`. Mesajul conține `{n_caps, caps[4]}` cu **index de slot** în tabela expeditorului (nu handle complet); kernelul regenerează handle-ul pentru receptor și validează slot + generație + `GRANT` + `origin != BOOT` + slot liber + `DEPTH_MAX`. Drepturile se copiază verbatim.
- **revoke** — `CAP_REVOKE(h)` cere `REVOKE`. Invalidează toți descendenții stricți ai `h.node_id` în toate procesele; `h` supraviețuiește. Mesajele IPC în coadă care referă un nod invalidat se aruncă integral (`E_MSG_REVOKED`). Revocatorul observă `{revoked_count}`; procesele afectate primesc `CAP_FAULT`.
- **[decizie propusă]** `CAP_DERIVE` cu `req` invalid respinge, nu maschează — tentativele devin auditabile.
- **Trade-off:** revocare eager (O(subarbore), plafonat de `DEPTH_MAX=4`) vs lazy (O(1) la utilizare). Recomand **eager**: lazy lasă procesul să scrie prin mapping până la următoarea verificare, iar testul din §6 nu ar distinge revocarea reală de una cosmetică.

## 3. Problema autorității ambientale
- **R1.** Niciun proces nu deține o capabilitate pe care nu a primit-o prin tabela de boot sau prin transfer IPC. Kernelul jurnalizează `CAP_ISSUE pid obj_type rights origin`; trace-ul de boot trebuie să conțină exact N intrări = tabela statică.
- **R2.** Un serviciu nu poate re-acorda un drept pe care l-a atenuat: structural imposibil (`new ⊆ old`, transfer verbatim, tranzitiv).
- **R3 (invariant de kernel).** Capabilitățile cu `origin=BOOT` nu sunt transferabile: `IPC_SEND` → `E_AMBIENT_TRANSFER`. Un serviciu care împrumută autoritate face `CAP_DERIVE` minim, transferă copilul, îl revocă la finalul cererii.
- Verificabil prin code review: (a) fiecare `ipc_send` cu capabilități precedat de `cap_derive` în aceeași funcție; (b) drepturile derivate sunt literal `const` submulțime, nu variabilă; (c) niciun cap derivat în variabilă globală/statică; (d) `E_AMBIENT_TRANSFER` în trace = defect.

## 4. Tabela de capabilități per serviciu
| Serviciu | Cap primit la boot | Drepturi | Nu primește niciodată |
|---|---|---|---|
| serial console | `frame_uart`, `irq_uart`, `ep_log` | `WRITE\|MAP` / `BIND_IRQ\|SIGNAL` / `WRITE\|SIGNAL` | `EXEC`, `GRANT`, frame-uri străine, spawn |
| memory allocator | `pool_frames`, `ep_alloc` | `DERIVE\|MAP\|DESTROY` / `WRITE\|SIGNAL` | `EXEC`, `GRANT`, `READ`/`WRITE` pe frame-urile pe care le împarte |
| timer | `irq_timer`, `ep_timer`, `frame_hpet` | `BIND_IRQ` / `WRITE\|SIGNAL` / `WRITE\|MAP` | `READ` pe frame-uri, `GRANT`, `SPAWN` |
| filesystem stub | `ep_fs`, `frame_blk` | `READ\|WRITE\|SIGNAL` / `READ\|WRITE\|MAP` | `GRANT`, `EXEC`, `pool_frames`, `SPAWN` |
| process spawn | `ep_spawn`, `pool_frames`, `frame_elf`, `cap_task` | `READ\|WRITE\|SIGNAL` / `DERIVE\|MAP` / `READ\|MAP` / `SPAWN\|DESTROY` | `EXEC` pe orice frame, `WRITE` pe frame-urile clientului, serial, filesystem |

BootInfo nu transportă drepturi — doar resurse. **[decizie propusă]** serial primește `WRITE` fără `READ` pe UART în v1.

## 5. Câmpuri BootInfo v1 cerute de modelul de capabilități (de înghețat în Faza I)
1. `memory_map[] {type, phys_start, phys_len, uefi_attribs}` — după `ExitBootServices` harta firmware dispare; cacheability-ul (WB vs UC) nu mai poate fi dedus.
2. `map_desc_size`, `map_key` — parcurgere fără re-interogare; `map_key` nu se poate recupera.
3. `rsdp_phys`, `rsdp_checksum` — fără ACPI nu există controller de întreruperi.
4. `framebuffer {phys, width, height, stride, pixel_format}` — handle-ul GOP moare la `ExitBootServices`.
5. `initrd_phys`, `initrd_len` — imaginile serviciilor userspace.
6. `kernel_phys_start`, `kernel_phys_len`, `kernel_phnum` — construirea tabelelor de pagini fără presupuneri; excluderea propriei imagini din pool.
7. `loader_reserved[] {start, len}` — altfel regiunile loaderului devin frame-uri.
8. `boot_slot`, `boot_reason` — audit de revocare (Faza II) și rollback (Faza V).
9. `debug_serial {base_port, baud, present}` — kernelul loghează înainte de drivere.
10. Antet: `abi_version`, `abi_size`, `flags`, `checksum` — respinge un loader incompatibil în loc să interpreteze greșit structura.

## 6. Test de acceptare pentru revocare (QEMU)
`tests/revocation_qemu.sh`, trei procese: `broker` (deține `F0`: `READ|WRITE|DERIVE|REVOKE`), `holder` (`F1` derivat), `control` (`F2`, alias al aceleiași pagini fizice).
1. `broker`: `CAP_DERIVE(F0, READ|WRITE)` → `F1`, transferat prin IPC. Log: `CAP_XFER F1 pid=2 rights=0x0003`.
2. `holder`: mapează `F1`, scrie `MAGIC1` prin store direct la VA, afișează `HOLDER WRITE OK`.
3. `control`: `CAP_REVOKE(F0)`.
4. `holder`: scrie `MAGIC2` la aceeași VA, tot prin store direct (nu syscall).
5. `control`: citește prin `F2`.

Pass = (a) `HOLDER WRITE OK` înainte de revocare; (b) `CAP_REVOKE root=1 revoked=1`; (c) `holder` primește `CAP_FAULT` sau page fault mapat pe `E_CAP_REVOKED` în ≤100 ms; (d) pagina conține `MAGIC1`, nu `MAGIC2`; (e) `REVOCATION_TEST PASS`, exit 0.
Fail dacă: al doilea `OK`, pagina conține `MAGIC2`, `revoked=0`, lipsa `CAP_FAULT`. Testul pică deliberat dacă revocarea doar actualizează o înregistrare de politică — store-ul direct nu trece prin kernel, deci doar demaparea reală a PTE-ului îl oprește.

## Ce NU închide
Riscul B (DMA/IOMMU): `frame_*` pentru un dispozitiv bus-master rămâne o promisiune goală până la domeniul de traducere. Riscul C (rădăcina de încredere a boot-ului).
