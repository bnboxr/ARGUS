use super::*;
use std::fmt::Write as _;

use crate::audit::utc;
impl Board {
    pub(super) fn report(&self, home: &Path, index: usize) -> Result<String> {
        let p = self.people.get(index).context("Selectează un agent")?;
        let mut s = format!(
            "Diagnostic A{} · {} · {}\nPlan {} · {}\nȚintă individuală · {}\n",
            index + 1,
            p.file,
            utc(now()),
            self.id,
            self.goal,
            p.target
        );
        let mode = if !self.testing {
            "Propuneri"
        } else if self.native {
            "Analiză nativă"
        } else {
            "Cargo în copie izolată"
        };
        writeln!(s,"Mod · {mode}\n\nCe am observat\n{} pași acceptați · {} încercări consecutive respinse · {} reluări după verificări eșuate",p.step,p.fails,p.repairs)?;
        if let Some((at, level, reason)) = &p.alert {
            writeln!(
                s,
                "Ultima alertă · {} · {} · A{} · {reason}",
                utc(*at),
                level,
                index + 1
            )?
        }
        if let Some((hash, n, total)) = &p.coverage {
            writeln!(s,"Pagini transmise și confirmate prin răspuns valid · {n}/{total} octeți · SHA-256 {hash}")?;
        }
        let hypothesis = if !p.error.is_empty() {
            "Un pas a fost respins sau o resursă a lipsit. Vezi motivul de mai sus."
        } else if !p.feedback.is_empty() {
            "O verificare a eșuat. Cauza poate fi în cod sau în configurație."
        } else {
            "Nu există un defect confirmat pentru această etapă."
        };
        writeln!(s,"\nCe cred\n{hypothesis}\nRaportul descrie evenimente observabile. Nu poate confirma intenția unui model.\n\nCe am încercat")?;
        let actor = format!("A{}", index + 1);
        for (t, a, message) in &self.events {
            if a == &actor
                || a == "ARGUS"
                || a == "Tu → toți"
                || a.ends_with(&format!(" → {actor}"))
                || a.starts_with(&format!("{actor} → "))
            {
                writeln!(s, "{} · {a} · {message}", utc(*t))?
            }
        }
        writeln!(
            s,
            "\nCe s-a reparat\nSursă · {}\nRevizie propusă · {}",
            if p.base.is_empty() {
                "necunoscută"
            } else {
                &p.base
            },
            if p.blob.is_empty() {
                "nicio modificare"
            } else {
                &p.blob
            }
        )?;
        if !p.excerpt.is_empty() {
            writeln!(s, "Ultimul fragment de diferență\n{}", p.excerpt)?
        }
        writeln!(s, "Explicația agentului · {}", p.note)?;
        if let Some(review) = self.critic_label(index) {
            writeln!(s, "{review}\nReluări cerute de critic · {}", p.rejections)?
        }
        if self.applied.is_empty() {
            writeln!(s, "Niciun lot aplicat de această echipă.")?
        } else {
            writeln!(s, "Lot aplicat la un moment anterior · {}", self.applied)?
        }
        for r in p.receipt.iter().chain(self.joint.iter()) {
            let check = validate(self, home, r);
            writeln!(
                s,
                "{} · {} · {} ms · dovadă {}\nSursă {}\nCandidat {}\nLot {}\n{:?}\n{}",
                r.actor,
                r.id,
                r.elapsed_ms,
                if check.is_ok() {
                    "intactă"
                } else {
                    "incompletă sau modificată"
                },
                r.base,
                r.candidate,
                r.patch,
                r.stages,
                r.report
            )?;
        }
        writeln!(
            s,
            "\nCe mai trebuie verificat\n{}\n{}",
            p.feedback,
            if self.joint.is_none() {
                "Lipsește o verificare comună reușită. Verifică fiecare diferență și reia planul."
            } else {
                "Rezultatele descriu versiunile indicate. Reia verificarea dacă sursele s-au schimbat. Verifică funcționarea pe hardware-ul țintă."
            }
        )?;
        Ok(s)
    }
}
pub(super) fn validate(board: &Board, home: &Path, r: &jobs::Receipt) -> Result<()> {
    ensure!(valid_id(&r.id), "ID dovadă invalid");
    let folder = board.dir(home).join("checks").join(&r.id);
    let path = folder.join("receipt.json");
    ensure!(
        path.symlink_metadata()?.is_file()
            && path.metadata()?.len() < 100000
            && fs::read(path)? == serde_json::to_vec_pretty(r)?,
        "Raport de verificare schimbat"
    );
    let file = folder.join("cargo.log");
    ensure!(
        file.symlink_metadata()?.is_file()
            && file.metadata()?.len() < 18_000_000
            && sha(fs::read(file)?) == r.log_hash,
        "Jurnal schimbat"
    );
    Ok(())
}
