//! Written Romanian to spoken Romanian. Pure text, no audio and no I/O.
//! Digits, paths, units and acronyms are expanded before synthesis.
const UNITS: [&str; 20] = [
    "zero",
    "unu",
    "doi",
    "trei",
    "patru",
    "cinci",
    "șase",
    "șapte",
    "opt",
    "nouă",
    "zece",
    "unsprezece",
    "doisprezece",
    "treisprezece",
    "paisprezece",
    "cincisprezece",
    "șaisprezece",
    "șaptesprezece",
    "optsprezece",
    "nouăsprezece",
];
const TENS: [&str; 10] = [
    "",
    "",
    "douăzeci",
    "treizeci",
    "patruzeci",
    "cincizeci",
    "șaizeci",
    "șaptezeci",
    "optzeci",
    "nouăzeci",
];
const MONTHS: [&str; 12] = [
    "ianuarie",
    "februarie",
    "martie",
    "aprilie",
    "mai",
    "iunie",
    "iulie",
    "august",
    "septembrie",
    "octombrie",
    "noiembrie",
    "decembrie",
];
/// Gender of the counted noun. Only 1, 2 and their compounds change.
#[derive(Clone, Copy, PartialEq)]
enum Noun {
    None,
    Masculine,
    Feminine,
    Neuter,
}
fn below_hundred(n: u64, g: Noun, out: &mut Vec<&'static str>) {
    let two = matches!(g, Noun::Feminine | Noun::Neuter);
    if n == 12 && two {
        out.push("douăsprezece");
    } else if n < 20 {
        out.push(match (n, g) {
            (1, Noun::Masculine | Noun::Neuter) => "un",
            (1, Noun::Feminine) => "o",
            (2, _) if two => "două",
            _ => UNITS[n as usize],
        });
    } else {
        out.push(TENS[(n / 10) as usize]);
        if n % 10 > 0 {
            out.push("și");
            out.push(match n % 10 {
                1 if g == Noun::Feminine => "una",
                2 if two => "două",
                d => UNITS[d as usize],
            });
        }
    }
}
fn cardinal(n: u64, g: Noun) -> String {
    if n == 0 {
        return UNITS[0].into();
    }
    let mut out = vec![];
    let mut rest = n;
    for (size, one, many, gender) in [
        (1_000_000_000, "un miliard", "miliarde", Noun::Neuter),
        (1_000_000, "un milion", "milioane", Noun::Neuter),
        (1000, "o mie", "mii", Noun::Feminine),
    ] {
        let k = rest / size;
        rest %= size;
        if k == 1 {
            out.push(one.to_owned());
        } else if k > 1 {
            out.push(cardinal(k, gender));
            if needs_de(k) {
                out.push("de".into());
            }
            out.push(many.into());
        }
    }
    let mut small = vec![];
    match rest / 100 {
        0 => (),
        1 => small.push("o sută"),
        2 => small.push("două sute"),
        h => small.extend([UNITS[h as usize], "sute"]),
    }
    if rest % 100 > 0 {
        // "o sută unu fișiere" keeps the bare form after hundreds.
        let g = if n > 100 && rest % 100 == 1 {
            Noun::None
        } else {
            g
        };
        below_hundred(rest % 100, g, &mut small);
    }
    out.extend(small.into_iter().map(str::to_owned));
    out.join(" ")
}
fn needs_de(n: u64) -> bool {
    n >= 20 && (n % 100 == 0 || n % 100 >= 20)
}
fn noun(word: &str, n: u64) -> Noun {
    let w = word.to_lowercase();
    if w.is_empty() || !w.chars().all(char::is_alphabetic) {
        return Noun::None;
    }
    if [
        "pași",
        "biți",
        "octeți",
        "ani",
        "parametri",
        "pixeli",
        "agenți",
        "metri",
        "lei",
        "oameni",
        "utilizatori",
        "algoritmi",
        "termeni",
        "băieți",
        "prieteni",
        "bani",
        "pointeri",
    ]
    .contains(&w.as_str())
    {
        return Noun::Masculine;
    }
    if [
        "și",
        "sau",
        "din",
        "de",
        "la",
        "în",
        "cu",
        "pe",
        "este",
        "e",
        "sunt",
        "are",
        "iar",
        "dar",
        "până",
        "ori",
        "a",
        "au",
        "nu",
        "se",
        "pentru",
        "înseamnă",
        "plus",
        "minus",
        "egal",
    ]
    .contains(&w.as_str())
    {
        return Noun::None;
    }
    if n == 1 && (w.ends_with('ă') || w.ends_with("ie") || w.ends_with("are")) {
        Noun::Feminine
    } else {
        Noun::Neuter
    }
}
fn digits(s: &str) -> String {
    s.chars()
        .filter_map(|c| c.to_digit(10))
        .map(|d| UNITS[d as usize])
        .collect::<Vec<_>>()
        .join(" ")
}
fn whole(s: &str, g: Noun) -> String {
    // Leading zeros and long identifiers are read digit by digit.
    if s.len() > 12 || (s.len() > 1 && s.starts_with('0')) {
        digits(s)
    } else {
        cardinal(s.parse().unwrap_or(0), g)
    }
}
fn number(s: &str, next: &str) -> String {
    let parts: Vec<_> = s.split('.').collect();
    if parts.len() == 3 && parts[2].len() == 4 && parts[0].len() <= 2 && parts[1].len() <= 2 {
        if let (Ok(d @ 1..=31), Ok(m @ 1..=12)) =
            (parts[0].parse::<u64>(), parts[1].parse::<usize>())
        {
            let day = if d == 1 {
                "întâi".into()
            } else {
                cardinal(d, Noun::None)
            };
            return format!("{day} {} {}", MONTHS[m - 1], whole(parts[2], Noun::Neuter));
        }
    }
    if parts.len() > 1
        && (1..=3).contains(&parts[0].len())
        && !parts[0].starts_with('0')
        && parts[1..].iter().all(|p| p.len() == 3)
    {
        let joined = parts.concat();
        let n = joined.parse().unwrap_or(0);
        return whole(&joined, noun(next, n));
    }
    if let Some((a, b)) = s.split_once(':') {
        if !b.contains(':') {
            return format!(
                "{} și {}",
                whole(a, Noun::Feminine),
                cardinal(b.parse().unwrap_or(0), Noun::Neuter)
            );
        }
    }
    for (mark, word) in [('/', "din"), (',', "virgulă"), ('.', "punct"), (':', "și")] {
        if s.contains(mark) {
            return s
                .split(mark)
                .map(|p| number(p, ""))
                .collect::<Vec<_>>()
                .join(&format!(" {word} "));
        }
    }
    let n = s.parse().unwrap_or(0);
    whole(s, noun(next, n))
}
fn unit(s: &str) -> Option<(&'static str, &'static str, Noun)> {
    Some(match s {
        "ms" => ("milisecundă", "milisecunde", Noun::Feminine),
        "s" => ("secundă", "secunde", Noun::Feminine),
        "B" => ("octet", "octeți", Noun::Masculine),
        "KB" | "kB" | "KiB" => ("kilooctet", "kiloocteți", Noun::Masculine),
        "MB" | "MiB" => ("megaoctet", "megaocteți", Noun::Masculine),
        "GB" | "GiB" => ("gigaoctet", "gigaocteți", Noun::Masculine),
        "Hz" => ("hertz", "hertzi", Noun::Masculine),
        "kHz" => ("kilohertz", "kilohertzi", Noun::Masculine),
        "GHz" => ("gigahertz", "gigahertzi", Noun::Masculine),
        "px" => ("pixel", "pixeli", Noun::Masculine),
        "km" => ("kilometru", "kilometri", Noun::Masculine),
        "kg" => ("kilogram", "kilograme", Noun::Neuter),
        "€" => ("euro", "euro", Noun::Masculine),
        "$" => ("dolar", "dolari", Noun::Masculine),
        _ => return None,
    })
}
fn measured(value: &str, u: (&str, &str, Noun)) -> String {
    match value.parse::<u64>() {
        Ok(1) => format!("{} {}", cardinal(1, u.2), u.0),
        Ok(n) => format!(
            "{}{} {}",
            cardinal(n, u.2),
            if needs_de(n) { " de" } else { "" },
            u.1
        ),
        _ => format!("{} {}", number(value, ""), u.1),
    }
}
fn letters(s: &str) -> String {
    s.chars()
        .map(|c| match c.to_ascii_uppercase() {
            'A' => "a",
            'B' => "be",
            'C' => "ce",
            'D' => "de",
            'E' => "e",
            'F' => "ef",
            'G' => "ge",
            'H' => "haș",
            'I' => "i",
            'J' => "je",
            'K' => "ka",
            'L' => "el",
            'M' => "em",
            'N' => "en",
            'O' => "o",
            'P' => "pe",
            'Q' => "kiu",
            'R' => "er",
            'S' => "es",
            'T' => "te",
            'U' => "u",
            'V' => "ve",
            'W' => "dublu ve",
            'X' => "ics",
            'Y' => "igrec",
            'Z' => "zet",
            _ => "",
        })
        .collect::<Vec<_>>()
        .join(" ")
}
fn word(s: &str) -> String {
    let fixed = match s {
        "JSON" => "geison",
        "GGUF" => "ge guf",
        "ex" => "exemplu",
        "etc" => "etcetera",
        "nr" => "numărul",
        "dvs" => "dumneavoastră",
        "ARGUS" => "Argus",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.into();
    }
    let caps = s.len() > 1 && s.chars().all(|c| c.is_ascii_uppercase());
    let silent = !s.chars().any(|c| "AEIOU".contains(c));
    if caps
        && s.len() <= 5
        && (silent
            || matches!(
                s,
                "GPU" | "CPU" | "API" | "AI" | "UI" | "IDE" | "URL" | "USB"
            ))
    {
        return letters(s);
    }
    // camelCase becomes separate words.
    let mut out = String::new();
    let mut before = ' ';
    for c in s.chars() {
        if c.is_uppercase() && before.is_lowercase() {
            out.push(' ');
        }
        out.push(c);
        before = c;
    }
    out
}
fn links(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        let Some((label, tail)) = rest[i + 1..].split_once("](") else {
            break;
        };
        let Some(end) = tail.find(')').filter(|_| !label.contains(['[', '\n'])) else {
            break;
        };
        out.push_str(&rest[..i]);
        out.push_str(label);
        rest = &tail[end + 1..];
    }
    out + rest
}
/// Text ready for either local voice. Never empty for input with letters or digits.
pub fn spoken(text: &str) -> String {
    let text = links(text);
    let mut plain = String::new();
    for piece in text.split_whitespace() {
        if !plain.is_empty() {
            plain.push(' ');
        }
        if ["http://", "https://", "www."]
            .iter()
            .any(|p| piece.trim_start_matches(['(', '"', '<']).starts_with(p))
        {
            plain.push_str("adresa din text");
            if let Some(c) = piece.chars().last().filter(|c| ".,!?".contains(*c)) {
                plain.push(c);
            }
        } else {
            plain.push_str(piece);
        }
    }
    // Quotes carry no sound. Dropping them keeps the sentence ending visible.
    let c: Vec<char> = plain
        .replace(['"', '„', '“', '”', '«', '»'], "")
        .trim_start_matches(['-', '•', '–', '—', ' ', '>', '+'])
        .chars()
        .map(|c| match c {
            'ş' => 'ș',
            'ţ' => 'ț',
            'Ş' => 'Ș',
            'Ţ' => 'Ț',
            '’' | '‘' => '\'',
            _ => c,
        })
        .collect();
    let mut out = String::new();
    let gap = |out: &mut String| {
        if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    };
    let take = |from: usize, f: &dyn Fn(char) -> bool| {
        c[from..].iter().take_while(|x| f(**x)).collect::<String>()
    };
    let mut i = 0;
    while i < c.len() {
        let x = c[i];
        let next = c.get(i + 1).copied().unwrap_or(' ');
        let last = i.checked_sub(1).map_or(' ', |p| c[p]);
        if x.is_ascii_digit() {
            let mut end = i;
            while end < c.len()
                && (c[end].is_ascii_digit()
                    || ".,:/".contains(c[end]) && c.get(end + 1).is_some_and(char::is_ascii_digit))
            {
                end += 1;
            }
            let value: String = c[i..end].iter().collect();
            let space = usize::from(c.get(end) == Some(&' '));
            let tail = take(end + space, &|x| x.is_alphabetic() || "€$".contains(x));
            if last.is_alphabetic() {
                gap(&mut out);
            }
            if c.get(end + space) == Some(&'%') {
                out.push_str(&number(&value, ""));
                out.push_str(" la sută");
                i = end + space + 1;
            } else if let Some(u) = unit(&tail) {
                out.push_str(&measured(&value, u));
                i = end + space + tail.chars().count();
            } else {
                out.push_str(&number(&value, if space == 1 { &tail } else { "" }));
                i = end;
                if c.get(i).is_some_and(|x| x.is_alphabetic()) {
                    out.push(' ');
                }
            }
            continue;
        }
        if x.is_alphabetic() {
            let w = take(i, &|x| x.is_alphabetic());
            i += w.chars().count();
            // "ex." keeps the sentence going.
            if matches!(w.as_str(), "ex" | "nr" | "dvs") && c.get(i) == Some(&'.') {
                i += 1;
            } else if w == "ex" {
                out.push_str(&w);
                continue;
            }
            out.push_str(&word(&w));
            continue;
        }
        match x {
            ' ' => gap(&mut out),
            '.' if last.is_alphanumeric() && next.is_alphanumeric() => out.push_str(" punct "),
            '.' if next == '.' => {
                while c.get(i + 1) == Some(&'.') {
                    i += 1;
                }
                out.push_str("...");
            }
            '…' => out.push_str("..."),
            '.' | '!' | '?' | '\'' => out.push(x),
            ',' | ';' | ':' => {
                if next.is_alphanumeric() && last == ':' {
                    gap(&mut out);
                } else if x != ':' || next == ' ' {
                    out.push(x);
                } else {
                    gap(&mut out);
                }
            }
            '-' if last.is_alphabetic() && next.is_alphabetic() => out.push('-'),
            '-' if last == ' ' && next.is_ascii_digit() => out.push_str("minus "),
            '-' | '–' | '—' | '→' if last == ' ' && next == ' ' || x == '—' => {
                while out.ends_with(' ') {
                    out.pop();
                }
                if !out.is_empty() && !out.ends_with([',', '.', ':', ';', '!', '?']) {
                    out.push(',');
                }
                out.push(' ');
            }
            '(' | ')' => {
                while out.ends_with(' ') {
                    out.pop();
                }
                if !out.is_empty()
                    && !out.ends_with([',', '.', ':', ';', '!', '?'])
                    && !",.;:!?".contains(next)
                    && i + 1 < c.len()
                {
                    out.push(',');
                }
                gap(&mut out);
            }
            '&' => {
                gap(&mut out);
                out.push_str("și ");
            }
            '=' => {
                gap(&mut out);
                out.push_str("egal ");
            }
            '+' => {
                gap(&mut out);
                out.push_str("plus ");
            }
            '\u{300}'..='\u{36f}' => out.push(x),
            _ => gap(&mut out),
        }
        i += 1;
    }
    let mut out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    for (bad, good) in [
        (" ,", ","),
        (" .", "."),
        (" !", "!"),
        (" ?", "?"),
        (",,", ","),
    ] {
        while out.contains(bad) {
            out = out.replace(bad, good);
        }
    }
    if out.chars().any(char::is_alphanumeric) {
        let end = out.trim_end_matches('\'');
        if !end.ends_with(['.', '!', '?', '…']) {
            out.truncate(end.trim_end_matches([',', ';', ':', ' ']).len());
            out.push('.');
        }
    }
    out
}
/// Silence after a sentence, in milliseconds. Questions breathe a little longer.
pub fn breath(text: &str) -> u32 {
    match text.trim_end_matches(['\'', ' ']).chars().last() {
        Some('?') => 380,
        Some('.' | '!' | '…') => 300,
        Some(',' | ';' | ':') => 140,
        _ => 220,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_agree_with_the_noun() {
        for (a, b) in [
            ("Am 2 fișiere.", "Am două fișiere."),
            ("Am 2 pași.", "Am doi pași."),
            ("1 funcție și 1 fișier", "o funcție și un fișier."),
            ("21 de teste", "douăzeci și unu de teste."),
            ("12 erori", "douăsprezece erori."),
            (
                "Are 1.240 de linii",
                "Are o mie două sute patruzeci de linii.",
            ),
            ("În 2026", "În două mii douăzeci și șase."),
            ("Rămân 0", "Rămân zero."),
            ("pasul 2", "pasul doi."),
            ("22000 de rânduri", "douăzeci și două de mii de rânduri."),
        ] {
            assert_eq!(spoken(a), b);
        }
    }
    #[test]
    fn units_dates_and_versions() {
        for (a, b) in [
            ("190 MB", "o sută nouăzeci de megaocteți."),
            ("a durat 3 s", "a durat trei secunde."),
            ("45%", "patruzeci și cinci la sută."),
            ("versiunea 9.3.0", "versiunea nouă punct trei punct zero."),
            ("0,92 s", "zero virgulă nouăzeci și doi secunde."),
            (
                "Pe 26.12.2026 la 10:30",
                "Pe douăzeci și șase decembrie două mii douăzeci și șase la zece și treizeci.",
            ),
            ("Au trecut 3/4 teste", "Au trecut trei din patru teste."),
        ] {
            assert_eq!(spoken(a), b);
        }
    }
    #[test]
    fn code_and_markup_are_speakable() {
        for (a, b) in [
            (
                "Am schimbat src/voice.rs.",
                "Am schimbat src voice punct rs.",
            ),
            ("Funcția read_aloud()", "Funcția read aloud."),
            ("Vezi [ghidul](https://a.ro/x).", "Vezi ghidul."),
            ("Vezi https://a.ro/x?y=1.", "Vezi adresa din text."),
            ("- GPU și CPU", "ge pe u și ce pe u."),
            ("<laugh>Bună</laugh>", "laugh Bună laugh."),
            ("Gata 🎉 merge", "Gata merge."),
            ("Fişierul e „bun”", "Fișierul e bun."),
            ("Un test (rapid) trece", "Un test, rapid, trece."),
            ("Bine — hai", "Bine, hai."),
            (
                "Într-o clipă, de ex. acum",
                "Într-o clipă, de exemplu acum.",
            ),
            ("Așteaptă…", "Așteaptă..."),
        ] {
            assert_eq!(spoken(a), b);
        }
        assert!(!spoken("a <b> c").contains(['<', '>']));
    }
    #[test]
    fn any_text_is_safe() {
        for s in [
            "",
            "-",
            "...",
            "1.",
            "9:",
            "::",
            "((",
            "[a](",
            "[",
            "99999999999999999999",
            "1/0/",
            "e\u{301}",
            "-5",
            "a..b",
            "100000000000",
            "$5",
            "日本",
        ] {
            let v = spoken(s);
            assert!(!v.contains('<'), "{v}");
        }
    }
}
