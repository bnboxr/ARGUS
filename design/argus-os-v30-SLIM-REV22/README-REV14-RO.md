# ARGUS REV14 — ORBIT / NEUTRAL / BOOT CONSOLE

Arhivă consolidată peste instalația V30 REV9–13 deja înregistrată. Toate resursele REV13 sunt păstrate. Numele tehnice Obsidian rămân pentru compatibilitate. Nu este o distribuție ISO, nu reinstalează Kali.

## Ce este nou
- `tools/neutral.py` integrează corecția accentelor KDE și SDDM din patch-ul anterior; verifică valorile aplicate și face backup. Nu schimbă fundalul interior al aplicațiilor sau culorile ANSI. Listează separat culorile explicite din tema veche, fără a modifica arbitrar QML necunoscut.
- GRUB: `terminal-box` cu nouă fragmente BOXCUT neutre, padding 12 și poziție 15%/18%; meniul compact REV13 rămâne. Acesta este terminalul **gfxterm**, nu consola kernelului. `09_argus_console` setează culori text alb/gri pe negru. Generatorul scrie întâi într-un fișier candidat, verifică sintaxa și refuză orice diferență în afara secțiunii sale; salvează grub.cfg anterior. Nu schimbă opțiuni kernel, gfxpayload, intrări boot, UEFI, parole. Nu rulează grub-install. Dacă apare un conflict, nu reporni până la verificare.
- Aurorae: animație nativă hover / focus 160 ms, geometrie neschimbată. Aceasta este o tranziție de stare, nu o rotație continuă. Reflexiile terminal, SDDM și Plymouth din REV13 rămân animate. Dock, Topbar și decorații ferestre păstrează reflexia statică; lock screen păstrează interfața nativă și wallpaperul animat. Nu s-a introdus extensia orbitală continuă pentru aceste suprafețe: necesită cod nativ suplimentar testat pe KWin/Plasma 6.7.4, iar efectele shader au incompatibilități documentate. Nu pretindem uniformizare completă.
- Audit complet: `bash install.sh audit-full` include consola GRUB și culorile reziduale.

## Instalare peste REV13 (utilizator normal)
```
bash install.sh rev14 --apply
bash install.sh preview-sddm
```
Test SDDM obligatoriu, fără parolă reală în previzualizare. Numai dacă funcționează:
```
bash install.sh rev14-boot --confirm
sddm-greeter-qt6 --test-mode --theme /usr/share/sddm/themes/obsidian-forge-30
bash install.sh audit-full | tee ~/Downloads/ARGUS-AUDIT-REV14.txt
```
Nu reporni dacă un pas eșuează. Un conflict al generatorului GRUB nu este eroare de randare: schimbarea grub.cfg a fost refuzată; resursele deja actualizate rămân instalate. Nu se face restart automat. Mesajele firmware/kernel înaintea Plymouth rămân nemodificate. SDDM și Plymouth trebuie validate vizual. Dacă încă vezi cyan, auditul poate identifica sursa, dar fără fotografia sau textul exact al etapei nu se poate confirma că toate sursele au dispărut. 

## Validare
Teste statice și simulări Python; fără mediul Qt/KWin/GRUB activ de pe Kali. Nu garantăm randare identică sau FPS efectivi. Păstrează copiile de siguranță și nu aplica alte comenzi istorice din README-urile REV1–13.
