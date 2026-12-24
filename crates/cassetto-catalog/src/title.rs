//! Albumtitel deutscher Hörspiele auswerten: Folgennummer und Art des Albums
//! (Folge, Lieder-Album, Sammelbox, Hörbuch/Lesung).
//!
//! Bewusst ohne Regex-Bibliothek: kleine Scanner über die Zeichen. Die
//! Heuristik ist absichtlich vorsichtig: Lieber keine Nummer (dann zählt das
//! Erscheinungsdatum) als eine falsche.

/// Art eines Albums.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AlbumKind {
    /// normale Hörspielfolge
    Episode,
    /// Lieder, Songs, Hits, Karaoke, Soundtrack, Musical, Best of …
    Music,
    /// Sammelbox, „Folgen 1–3“, Gesamtausgabe …
    Collection,
    /// Hörbuch, Lesung (neben dem Hörspiel oft doppelt vorhanden)
    Audiobook,
}

impl AlbumKind {
    /// Text für die Eltern-App
    pub fn label(self) -> &'static str {
        match self {
            AlbumKind::Episode => "Folge",
            AlbumKind::Music => "Lieder",
            AlbumKind::Collection => "Sammelbox",
            AlbumKind::Audiobook => "Hörbuch",
        }
    }
}

/// Schlüsselwörter vor einer Folgennummer („Folge 12“, „Nr. 12“ …).
const NUMBER_KEYWORDS: &[&str] = &[
    "folge",
    "teil",
    "nr",
    "nummer",
    "episode",
    "band",
    "fall",
    "vol",
    "volume",
    "hörspiel",
    "staffel",
];

fn is_year(n: i64, digits: usize) -> bool {
    digits == 4 && (1900..=2099).contains(&n)
}

/// Ziffern ab `i` lesen (höchstens 4; mehr = keine Folgennummer).
fn digits_at(chars: &[char], i: usize) -> Option<(i64, usize)> {
    let mut j = i;
    while j < chars.len() && chars[j].is_ascii_digit() {
        j += 1;
    }
    let len = j - i;
    if len == 0 || len > 4 {
        return None;
    }
    let n: i64 = chars[i..j].iter().collect::<String>().parse().ok()?;
    Some((n, len))
}

fn skip_spaces(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    i
}

/// Folgennummer aus dem Titel, z. B. „Folge 12: …“, „012/…“, „Nr. 12“,
/// „Teil 12“, „Die Schule der magischen Tiere 12: …“, „… (12)“.
/// `None`, wenn keine Nummer erkennbar ist (dann zählt das Datum).
pub fn episode_number(title: &str) -> Option<i64> {
    episode_number_at(title).map(|(n, _)| n)
}

/// Folgennummer und wo ihre Angabe beginnt (Zeichen-Index im Titel: das
/// Schlüsselwort bzw. die Zahl). Der Text davor ist der Reihen-Präfix
/// ([`series_prefix`]).
fn episode_number_at(title: &str) -> Option<(i64, usize)> {
    let lower: Vec<char> = title.to_lowercase().chars().collect();
    if has_episode_range(&lower) {
        // Sammelbox („Folgen 1-3“): keine einzelne Folge
        return None;
    }
    keyword_hit(&lower, NUMBER_KEYWORDS)
        .map(|(pos, n, _)| (n, pos))
        .or_else(|| leading_number(&lower).map(|n| (n, 0)))
        .or_else(|| hash_number(&lower))
        .or_else(|| series_number(&lower))
        .or_else(|| trailing_parenthesized(&lower))
}

/// Reihe, zu der die Nummer gehört: normalisierter Text vor der
/// Nummernangabe. „Folge 12: …“ und „012/…“ → `""`, „Benjamin Minis - Folge
/// 8: …“ → `"benjaminminis"`, „Englisch lernen mit Bibi Blocksberg - Folge
/// 3 - …“ → `"englischlernenmitbibiblocksberg"`. `None` ohne Nummer.
pub fn series_prefix(title: &str) -> Option<String> {
    let (_, pos) = episode_number_at(title)?;
    let head: String = title.to_lowercase().chars().take(pos).collect();
    Some(normalized(&head))
}

/// Titel hinter der Folgennummer, normalisiert: „Folge 12: Das Rätsel“ und
/// „Benjamin Minis - Folge 12: Das Rätsel“ → `"dasrätsel"`. Erkennt
/// Neuauflagen mit Reihen-Präfix (dieselbe Folge, kein eigene Zählung).
/// `None` ohne Nummer.
pub fn episode_rest(title: &str) -> Option<String> {
    let (_, pos) = episode_number_at(title)?;
    let chars: Vec<char> = title.chars().collect();
    let mut i = pos.min(chars.len());
    while i < chars.len() && !chars[i].is_ascii_digit() {
        i += 1;
    }
    while i < chars.len() && chars[i].is_ascii_digit() {
        i += 1;
    }
    let rest: String = chars[i..].iter().collect();
    Some(normalized(&rest))
}

/// Kommt die Nummer aus „Teil/Vol./Band N“? Solche Nummern zählen innerhalb
/// einer Geschichte („Teil 1“ gibt es bei vielen Folgen) und taugen nicht
/// zum Erkennen doppelter Alben.
pub fn number_is_part(title: &str) -> bool {
    let lower: Vec<char> = title.to_lowercase().chars().collect();
    if has_episode_range(&lower) {
        return false;
    }
    keyword_hit(&lower, NUMBER_KEYWORDS)
        .is_some_and(|(_, _, kw)| matches!(kw, "teil" | "vol" | "volume" | "band"))
}

/// „Folge 12“, „Nr.12“, „Teil 3“, „Vol. 4“ – Schlüsselwort am Wortanfang,
/// danach höchstens Leerzeichen/Punkt/Doppelpunkt/#, dann die Zahl. Eine
/// Spanne („Folge 1-3“) ist keine Nummer.
fn keyword_number_with(c: &[char], keywords: &[&'static str]) -> Option<i64> {
    keyword_hit(c, keywords).map(|(_, n, _)| n)
}

/// Erster Treffer (Position, Nummer, Schlüsselwort).
fn keyword_hit(c: &[char], keywords: &[&'static str]) -> Option<(usize, i64, &'static str)> {
    let mut best: Option<(usize, i64, &'static str)> = None;
    for kw in keywords {
        let k: Vec<char> = kw.chars().collect();
        let mut i = 0;
        while i + k.len() <= c.len() {
            // „Mini-Fall 09“, „Kurz-Folge 3“: zweiter Teil eines
            // Bindestrich-Worts ist eine eigene Zählung, keine Folgennummer
            let at_word_start = i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '-');
            if at_word_start && c[i..i + k.len()] == k[..] {
                let mut j = i + k.len();
                // Wort muss hier enden („Folgen“ ist keine „Folge“)
                if j < c.len() && c[j].is_alphabetic() {
                    i += 1;
                    continue;
                }
                while j < c.len() && matches!(c[j], ' ' | '.' | ':' | '#' | '\u{a0}') {
                    j += 1;
                }
                if let Some((n, len)) = digits_at(c, j)
                    && !is_year(n, len)
                    && !is_range(c, j + len)
                    && best.is_none_or(|(pos, _, _)| i < pos)
                {
                    best = Some((i, n, kw));
                }
            }
            i += 1;
        }
    }
    best
}

/// Nach der Zahl folgt „-3“, „–3“, „ bis 3“: Spanne (Sammelbox).
fn is_range(c: &[char], i: usize) -> bool {
    let j = skip_spaces(c, i);
    if j < c.len() && matches!(c[j], '-' | '–' | '&' | '+') {
        let k = skip_spaces(c, j + 1);
        return k < c.len() && c[k].is_ascii_digit() && c[j] != '+';
    }
    let rest: String = c[j.min(c.len())..].iter().take(3).collect();
    rest == "bis"
        && c.get(skip_spaces(c, j + 3))
            .is_some_and(|d| d.is_ascii_digit())
}

/// „012/und der Super-Papagei“, „12: …“, „12 - …“, „12. …“ am Anfang.
/// „101 Dalmatiner“ (nur Leerzeichen) zählt nicht.
fn leading_number(c: &[char]) -> Option<i64> {
    let i = skip_spaces(c, 0);
    let (n, len) = digits_at(c, i)?;
    if is_year(n, len) || is_range(c, i + len) {
        return None;
    }
    let j = skip_spaces(c, i + len);
    match c.get(j) {
        Some('/' | ':' | '–' | ')') => Some(n),
        // „12. Das Baumhaus“, aber nicht „7. Sinn“ ohne Leerzeichen danach? –
        // beides hat ein Leerzeichen; nur am Titelanfang zählt es.
        Some('.') => Some(n),
        // „12 - Titel“, aber nicht „12-teilig“
        Some('-') if j > i + len => Some(n),
        _ => None,
    }
}

/// „#12“
fn hash_number(c: &[char]) -> Option<(i64, usize)> {
    let i = c.iter().position(|&x| x == '#')?;
    let (n, len) = digits_at(c, i + 1)?;
    (!is_year(n, len)).then_some((n, i))
}

/// Reihenname, Zahl, Trenner: „Die Schule der magischen Tiere 12: Voll
/// erwischt!“, „Der kleine Drache Kokosnuss 12 - Hörspiel“. Die Zahl steht
/// hinter einem Wort, danach kommt „:“, „ - “ oder „–“.
fn series_number(c: &[char]) -> Option<(i64, usize)> {
    let mut i = 2;
    while i < c.len() {
        if c[i].is_ascii_digit()
            && c[i - 1] == ' '
            && c[i - 2].is_alphabetic()
            && let Some((n, len)) = digits_at(c, i)
        {
            let after = i + len;
            if !is_year(n, len) && !is_range(c, after) {
                let j = skip_spaces(c, after);
                let sep = match c.get(j) {
                    Some(':' | '–' | '/') => true,
                    Some('-') => j > after, // „12 - “, nicht „12-teilig“
                    _ => false,
                };
                if sep {
                    return Some((n, i));
                }
            }
            i = after;
            continue;
        }
        i += 1;
    }
    None
}

/// „Paw Patrol (12)“ am Ende
fn trailing_parenthesized(c: &[char]) -> Option<(i64, usize)> {
    let s: String = c.iter().collect();
    let t = s.trim_end().strip_suffix(')')?;
    let open = t.rfind('(')?;
    let inner = t[open + 1..].trim();
    if inner.is_empty() || inner.len() > 3 || !inner.chars().all(|d| d.is_ascii_digit()) {
        return None;
    }
    Some((inner.parse().ok()?, t[..open].chars().count()))
}

const MUSIC_WORDS: &[&str] = &[
    "lieder",
    "liederalbum",
    "liederbuch",
    "song",
    "songs",
    "hits",
    "karaoke",
    "musik",
    "soundtrack",
    "singalong",
    "playback",
    "instrumental",
    "instrumentals",
    "titelsong",
    "titellied",
    "mitsingen",
    "musical",
    "disco",
    "remix",
    "remixes",
    // „Hexentanz (feat. NALA, Fia)“, „(gesungen von …)“: Singles mit Liedern
    "feat",
    "featuring",
    "gesungen",
];

const COLLECTION_WORDS: &[&str] = &[
    "box",
    "boxset",
    "sammelbox",
    "sammelband",
    "gesamtausgabe",
    "collection",
    "megabox",
    "komplettbox",
    "jubiläumsbox",
    "hörspielbox",
    "sammlung",
];

const AUDIOBOOK_WORDS: &[&str] = &[
    "hörbuch",
    "hörbücher",
    "lesung",
    "ungekürzt",
    "ungekürzte",
    "gekürzte",
    "autorenlesung",
];

fn is_music_word(w: &str) -> bool {
    MUSIC_WORDS.contains(&w)
        || (w.ends_with("lieder") && w != "flieder")
        || (w.starts_with("lieder") && !w.starts_with("liedermacher"))
        || (w.ends_with("songs") && w.len() > 5)
        // „Partysong: Der Affe ist los“
        || (w.ends_with("song") && w.len() > 4)
        || (w.ends_with("hits") && w.len() > 4)
        || (w.ends_with("musik") && w.len() > 5)
}

/// Vorsilben echter Boxen („Geschenkbox“); „Zauberbox“ ist ein Folgentitel.
const BOX_PREFIXES: &[&str] = &[
    "sammel",
    "mega",
    "komplett",
    "jubiläums",
    "hörspiel",
    "geschenk",
    "fan",
    "folgen",
    "kult",
    "cd",
    "spar",
    "super",
    "luxus",
    "deluxe",
    "premium",
];

/// Verben auf „-folgen“ („Fünf Freunde verfolgen …“, „Regeln befolgen“):
/// keine Sammlung. Ganze Wörter („Sommerfolgen“ endet auf „erfolgen“), dazu
/// Zusammensetzungen mit „-verfolgen“ („mitverfolgen“).
const FOLGEN_VERBS: &[&str] = &["verfolgen", "befolgen", "erfolgen", "nachfolgen"];

fn is_folgen_verb(w: &str) -> bool {
    FOLGEN_VERBS.contains(&w) || w.ends_with("verfolgen")
}

/// `numbered`: Titel hat ein klares „Folge N“ – dann ist ein Wort auf
/// „-folgen“ Teil des Folgentitels, keine Sammlung.
fn is_collection_word(w: &str, numbered: bool) -> bool {
    COLLECTION_WORDS.contains(&w)
        // „Weihnachtsfolgen“, „Sommerfolgen“ (viele Folgen in einem Album);
        // „Hexspruch mit Folgen“ (allein stehend) nicht
        || (!numbered
            && w.ends_with("folgen")
            && w.len() > "folgen".len()
            && !is_folgen_verb(w))
        || w.ends_with("boxset")
        || w.strip_suffix("box")
            .is_some_and(|pre| BOX_PREFIXES.contains(&pre))
}

/// Wörter (Buchstaben/Ziffern) in Kleinbuchstaben; „Musik“ als Bestimmungswort
/// eines Bindestrich-Worts zählt nicht („Die Musik-Detektive“).
fn kind_words(title: &str) -> Vec<String> {
    let lower = title.to_lowercase();
    let mut out = Vec::new();
    for token in lower.split(|ch: char| !(ch.is_alphanumeric() || ch == '-')) {
        let parts: Vec<&str> = token.split('-').filter(|p| !p.is_empty()).collect();
        for (i, p) in parts.iter().enumerate() {
            if *p == "musik" && i + 1 < parts.len() {
                continue;
            }
            out.push((*p).to_owned());
        }
    }
    out
}

/// Klares „Folge 12“ / „Episode 12“ (keine Spanne) im Titel.
fn has_clear_episode_number(c: &[char]) -> bool {
    keyword_number_with(c, &["folge", "episode"]).is_some()
}

/// Art des Albums anhand des Titels. Reihenfolge: echte Box („Box“,
/// „Folgen 1-3“) → Hörbuch → klares „Folge N“ (schlägt Musik-Wörter wie in
/// „Folge 12: Die Musik des Teufels“) → Lieder → Folge.
pub fn classify(title: &str) -> AlbumKind {
    let w = kind_words(title);
    let lower = title.to_lowercase();
    let c: Vec<char> = lower.chars().collect();
    let numbered = has_clear_episode_number(&c);
    if w.iter().any(|x| is_collection_word(x, numbered))
        || has_episode_range(&c)
        || has_n_episodes(&w)
    {
        return AlbumKind::Collection;
    }
    if w.iter().any(|x| AUDIOBOOK_WORDS.contains(&x.as_str())) {
        return AlbumKind::Audiobook;
    }
    if numbered {
        return AlbumKind::Episode;
    }
    if w.iter().any(|x| is_music_word(x))
        || lower.contains("best of")
        || lower.contains("sing mit")
        || lower.contains("sing-along")
    {
        return AlbumKind::Music;
    }
    AlbumKind::Episode
}

/// So viele Kapitel hat keine einzelne Folge: Alben darüber sind
/// Sammlungen („Grusel-Fälle“ mit 369, „Weihnachtsfolgen“ mit 273 Kapiteln).
/// Längste echte Einzelalben der geprüften Reihen: Adventskalender (120),
/// ungekürzte Hörbücher (≈ 96).
pub const COLLECTION_MIN_TRACKS: u32 = 150;

/// Art eines Albums aus Titel und Kapitelzahl (siehe [`classify`]). Die
/// Kapitel-Regel gilt nur ohne Folgennummer (mit Sammelwort ist es ohnehin
/// eine Sammlung): Eine nummerierte Folge mit vielen Kapiteln bleibt eine
/// Folge.
pub fn classify_album(title: &str, total_tracks: u32) -> AlbumKind {
    match classify(title) {
        AlbumKind::Episode
            if total_tracks >= COLLECTION_MIN_TRACKS && episode_number(title).is_none() =>
        {
            AlbumKind::Collection
        }
        k => k,
    }
}

/// „Folgen 1-3“, „Folge 1–3“, „Folgen 4 bis 6“. „Teil 1 + 2“ ist eine
/// Doppelfolge, keine Box: nur Folge/Folgen/Episoden zählen.
fn has_episode_range(c: &[char]) -> bool {
    for kw in ["folgen", "folge", "episoden"] {
        let k: Vec<char> = kw.chars().collect();
        let mut i = 0;
        while i + k.len() <= c.len() {
            let start = i == 0 || !c[i - 1].is_alphanumeric();
            let end = c.get(i + k.len()).is_none_or(|x| !x.is_alphabetic());
            if start && end && c[i..i + k.len()] == k[..] {
                let j = skip_spaces(c, i + k.len());
                if let Some((_, len)) = digits_at(c, j)
                    && is_range(c, j + len)
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    false
}

/// „3 Folgen“, „Die ersten 3 Folgen“
fn has_n_episodes(w: &[String]) -> bool {
    w.windows(2).any(|p| {
        p[0].chars().all(|c| c.is_ascii_digit())
            // nicht „Abenteuer“/„Geschichten“: „Folge 18: Abenteuer im Zoo“
            && matches!(p[1].as_str(), "folgen" | "hörspiele" | "cds")
            && p[0].parse::<u32>().is_ok_and(|n| n >= 2)
    })
}

/// Titel zum Vergleichen (doppelte Alben): Kleinbuchstaben, nur Buchstaben
/// und Ziffern, ohne Zusätze in Klammern.
pub fn normalized(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0u32;
    for ch in title.to_lowercase().chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if depth == 0 && c.is_alphanumeric() => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_from_real_titles() {
        let cases: &[(&str, Option<i64>)] = &[
            ("Folge 1: Hexen gibt es doch", Some(1)),
            ("Folge 12: Das Rätsel am See", Some(12)),
            ("Folge 012: Der Wackelzahn", Some(12)),
            ("Folge 145: Der Hexengeburtstag", Some(145)),
            ("001/und der Super-Papagei", Some(1)),
            ("125/und der Feuerteufel", Some(125)),
            (
                "Die drei ??? Kids, Folge 42: Gefahr im Gruselschloss",
                Some(42),
            ),
            ("Nr. 12 – Der geheime Tunnel", Some(12)),
            ("Nr.7: Das große Rennen", Some(7)),
            ("Teil 3: Die Rückkehr", Some(3)),
            (
                "Die Schule der magischen Tiere 12: Voll erwischt!",
                Some(12),
            ),
            (
                "Der kleine Drache Kokosnuss 21 - Hörspiel zur Serie",
                Some(21),
            ),
            ("Leo Lausemaus - Folge 8", Some(8)),
            (
                "Paw Patrol Folge 31 - Die Fellfreunde retten den Zirkus",
                Some(31),
            ),
            (
                "Sternenschweif (Folge 50): Zauberhafte Glitzerfeen",
                Some(50),
            ),
            ("Conni: Conni geht zum Zahnarzt (Folge 3)", Some(3)),
            ("Benjamin Blümchen - Folge 100: Das Jubiläum", Some(100)),
            ("Pumuckl, Folge 7: Der verhängnisvolle Schlüssel", Some(7)),
            ("TKKG Junior - Folge 5: Gefährliche Verfolgung", Some(5)),
            ("12 - Feuerwehrmann Sam rettet den Tag", Some(12)),
            ("12. Das Baumhaus", Some(12)),
            ("Episode 4: Der Drachenflug", Some(4)),
            ("Vol. 3 – Ferien am Meer", Some(3)),
            ("Bobo Siebenschläfer #9", Some(9)),
            ("Paw Patrol (12)", Some(12)),
            (
                "Petronella Apfelmus - Hörspiel 4: Schneeballschlacht",
                Some(4),
            ),
            ("Teil 1 + 2: Das große Abenteuer", Some(1)),
            // keine Nummer
            ("101 Dalmatiner", None),
            ("Weihnachten 2020", None),
            ("Das große Sommerfest", None),
            ("Folgen 1-3", None),
            ("Die Hörspielbox Folge 1–3", None),
            ("Hörspiel-Box: Folgen 4 bis 6", None),
            ("Bibi Blocksberg - Das Original-Hörspiel zum Kinofilm", None),
            ("3er Box", None),
            ("Der 7. Sinn", None),
            ("Folge 2020: Silvester", None),
            ("Die 3 Freunde und das Gespenst", None),
        ];
        for (title, want) in cases {
            assert_eq!(episode_number(title), *want, "{title}");
        }
    }

    #[test]
    fn music_and_collections_are_recognized() {
        let music = [
            "Das Liederalbum",
            "Die schönsten Lieder",
            "Weihnachtslieder mit Benjamin Blümchen",
            "Bibi Blocksberg - Die besten Songs",
            "Party-Hits für Kinder",
            "Die größten Hits",
            "Karaoke-Album",
            "Musik aus der TV-Serie",
            "Der Original-Soundtrack zum Kinofilm",
            "Best of Bibi Blocksberg",
            "Sing mit Conni!",
            "Bibi Blocksberg - Das Musical",
            "Schlaflieder zum Einschlafen",
            "Liederzauber",
            "Tanzmusik für Kinder",
            "Der Titelsong",
        ];
        for t in music {
            assert_eq!(classify(t), AlbumKind::Music, "{t}");
        }
        let boxes = [
            "Folgen 1-3",
            "Folgen 1 – 3",
            "Die Hörspielbox Folge 1–3",
            "3er Box",
            "Die große Jubiläumsbox",
            "Sammelbox 2",
            "Hörspiel-Box: Folgen 4 bis 6",
            "Gesamtausgabe",
            "Die ersten 3 Folgen",
            "Paw Patrol - Folgen 31-36",
        ];
        for t in boxes {
            assert_eq!(classify(t), AlbumKind::Collection, "{t}");
        }
        let audiobook = [
            "Voll erwischt! (Ungekürzte Lesung)",
            "Das Hörbuch zum Film",
            "Autorenlesung",
        ];
        for t in audiobook {
            assert_eq!(classify(t), AlbumKind::Audiobook, "{t}");
        }
        let episodes = [
            "Folge 1: Hexen gibt es doch",
            "001/und der Super-Papagei",
            "Der Fliederbusch",
            "Flieder im Garten",
            "Folge 7: Der Liedermacher im Wald",
            "Teil 1 + 2: Das große Abenteuer",
            "Die Schule der magischen Tiere 12: Voll erwischt!",
            "Der kleine Drache Kokosnuss 21 - Hörspiel zur Serie",
            "Folge 12: Musikschule",
            "Folge 9: Die Musikanten von Bremen",
            "Folge 18: Abenteuer im Zoo",
            "Folge 3: Geschichten vom Bauernhof",
            "Bibi Blocksberg - Das Original-Hörspiel zum Kinofilm",
        ];
        for t in episodes {
            assert_eq!(classify(t), AlbumKind::Episode, "{t}");
        }
    }

    #[test]
    fn clear_episode_number_beats_music_and_box_like_words() {
        for t in [
            "Folge 12: Die Musik des Teufels",
            "Die Musik-Detektive",
            "Die Zauberbox",
            "Folge 4: Die Zauberbox",
            "Folge 8: Hits aus dem Hexenhaus",
        ] {
            assert_eq!(classify(t), AlbumKind::Episode, "{t}");
        }
        assert_eq!(episode_number("Folge 12: Die Musik des Teufels"), Some(12));
        assert_eq!(episode_number("Folge 4: Die Zauberbox"), Some(4));
        // echte Box-Begriffe gewinnen weiter
        for t in [
            "Folge 1: Die große Box",
            "Folgen 1-3",
            "Die Geschenkbox",
            "Hörspielbox Folge 7",
        ] {
            assert_eq!(classify(t), AlbumKind::Collection, "{t}");
        }
        // ohne „Folge N“ bleibt Musik Musik
        assert_eq!(classify("Musik aus der TV-Serie"), AlbumKind::Music);
        assert_eq!(classify("Die Musik zum Film"), AlbumKind::Music);
    }

    #[test]
    fn part_numbers_are_marked() {
        assert!(number_is_part("Teil 1: Der Anfang"));
        assert!(number_is_part("Vol. 3"));
        assert!(number_is_part("Band 2 - Die Rückkehr"));
        assert!(!number_is_part("Folge 12: Teil 1"));
        assert!(!number_is_part("012/und der Super-Papagei"));
        assert!(!number_is_part("Ohne Nummer"));
    }

    /// Muster aus den echten Albumtiteln von „Die drei ??? Kids“, „Bibi
    /// Blocksberg“ und „Benjamin Blümchen“ (Spotify, 23.11.2026).
    #[test]
    fn real_titles_of_three_series() {
        let cases: &[(&str, u32, AlbumKind, Option<i64>)] = &[
            ("080/Gefährlicher Nebel", 42, AlbumKind::Episode, Some(80)),
            (
                "Folge 104: Teuflische Küche",
                29,
                AlbumKind::Episode,
                Some(104),
            ),
            // eigene Zählung im Bindestrich-Wort: keine Folgennummer
            (
                "Mini-Fall/Der unsichtbare Dieb (Mini-Fall 09)",
                15,
                AlbumKind::Episode,
                None,
            ),
            ("Mini-Fall/Die Räuberjagd", 15, AlbumKind::Episode, None),
            (
                "Adventskalender - 24 Tage voller Spannung!",
                54,
                AlbumKind::Episode,
                None,
            ),
            (
                "Nacht unter Wölfen / Night among Wolves",
                52,
                AlbumKind::Episode,
                None,
            ),
            // viele Folgen in einem Album
            ("Grusel-Fälle", 369, AlbumKind::Collection, None),
            ("Magische Fälle", 292, AlbumKind::Collection, None),
            ("Weihnachtsfolgen", 273, AlbumKind::Collection, None),
            ("Sommerfolgen", 30, AlbumKind::Collection, None),
            (
                "Folge 167: Das Winterhexenfest",
                19,
                AlbumKind::Episode,
                Some(167),
            ),
            (
                "Folge 151: … rettet das Hexenfest",
                30,
                AlbumKind::Episode,
                Some(151),
            ),
            (
                "Folge 82: Hexspruch mit Folgen",
                26,
                AlbumKind::Episode,
                Some(82),
            ),
            (
                "Folge 73: Freitag, der 13.",
                14,
                AlbumKind::Episode,
                Some(73),
            ),
            (
                "Folge 22: 3x schwarzer Kater",
                43,
                AlbumKind::Episode,
                Some(22),
            ),
            (
                "Kampf um Kartoffelbrei (Special) - Teil 4: Eine Falle für Malicia",
                7,
                AlbumKind::Episode,
                Some(4),
            ),
            (
                "Englisch lernen mit Bibi Blocksberg - Folge 2 - Hexenfest in Stonehenge",
                13,
                AlbumKind::Episode,
                Some(2),
            ),
            (
                "Hörbuch: Bibi und Herr Fu (ungekürzt)",
                86,
                AlbumKind::Audiobook,
                None,
            ),
            (
                "Hörbuch: Was ist nur mit Papi los?",
                62,
                AlbumKind::Audiobook,
                None,
            ),
            (
                "Bibi Blocksberg: Die total verhexte Zeitreise (Original Filmmusik aus dem Kinofilm)",
                33,
                AlbumKind::Music,
                None,
            ),
            (
                "Bibi Blocksberg: Die total verhexte Zeitreise (Das Original-Hörspiel zum Kinofilm)",
                27,
                AlbumKind::Episode,
                None,
            ),
            ("Hexentanz (feat. NALA, Fia)", 1, AlbumKind::Music, None),
            (
                "Partysong: Der Affe ist los (gesungen von Cute Baby Miley)",
                1,
                AlbumKind::Music,
                None,
            ),
            (
                "Bibi Blocksberg Titellied aus den 80ern",
                1,
                AlbumKind::Music,
                None,
            ),
            (
                "Hexen hexen überall - Das neue Musical (mit allen Liedern)",
                36,
                AlbumKind::Music,
                None,
            ),
            (
                "Hörspiel zum 2. Kinofilm: und das Geheimnis der blauen Eulen",
                47,
                AlbumKind::Episode,
                None,
            ),
            (
                "Kurzgeschichte - Die verhexte Badeschlacht",
                3,
                AlbumKind::Episode,
                None,
            ),
            (
                "Benjamin Minis - Folge 8: Ein Osterei im Sommer",
                14,
                AlbumKind::Episode,
                Some(8),
            ),
            (
                "Gute-Nacht-Geschichten - Folge 37: Der Funkenregenbogen",
                16,
                AlbumKind::Episode,
                Some(37),
            ),
            (
                "Find's raus mit Benjamin: Das Liederalbum",
                12,
                AlbumKind::Music,
                None,
            ),
            ("Benjamin Blümchen Schlaflieder", 12, AlbumKind::Music, None),
            (
                "Folge 148: Benjamin als Rettungselefant",
                20,
                AlbumKind::Episode,
                Some(148),
            ),
        ];
        for (t, tracks, kind, n) in cases {
            assert_eq!(classify_album(t, *tracks), *kind, "{t}");
            if *kind != AlbumKind::Collection {
                assert_eq!(episode_number(t), *n, "{t}");
            }
        }
        // ungekürzte Hörbücher bleiben Hörbücher, auch mit vielen Kapiteln
        assert_eq!(
            classify_album("Hörbuch: Lang (Ungekürzt)", 300),
            AlbumKind::Audiobook
        );
    }

    #[test]
    fn folgen_verbs_are_not_collections() {
        let cases: &[(&str, u32, AlbumKind, Option<i64>)] = &[
            (
                "Folge 41: Fünf Freunde verfolgen die Strandräuber",
                24,
                AlbumKind::Episode,
                Some(41),
            ),
            ("Regeln befolgen", 12, AlbumKind::Episode, None),
            ("Die Spur verfolgen", 12, AlbumKind::Episode, None),
            ("Was nun erfolgen muss", 12, AlbumKind::Episode, None),
            ("Die Jagd mitverfolgen", 12, AlbumKind::Episode, None),
            ("Sommerfolgen", 30, AlbumKind::Collection, None),
            // „-folgen“ als Sammlung nur ohne klare Folgennummer
            ("Folge 7: Die Sommerfolgen", 20, AlbumKind::Episode, Some(7)),
            ("Weihnachtsfolgen", 40, AlbumKind::Collection, None),
            // viele Kapitel: nur ohne Folgennummer eine Sammlung
            (
                "Folge 150: Die lange Nacht",
                160,
                AlbumKind::Episode,
                Some(150),
            ),
            ("Die lange Nacht", 160, AlbumKind::Collection, None),
            ("Die Gruselbox", 10, AlbumKind::Episode, None),
            ("Folge 3: Die Megabox", 10, AlbumKind::Collection, None),
        ];
        for (t, tracks, kind, n) in cases {
            assert_eq!(classify_album(t, *tracks), *kind, "{t}");
            if *kind != AlbumKind::Collection {
                assert_eq!(episode_number(t), *n, "{t}");
            }
        }
    }

    #[test]
    fn episode_rest_is_the_title_after_the_number() {
        assert_eq!(
            episode_rest("Folge 12: Das Rätsel").as_deref(),
            Some("dasrätsel")
        );
        assert_eq!(
            episode_rest("Der kleine Drache Kokosnuss - Folge 012: Das Rätsel"),
            episode_rest("Folge 12: Das Rätsel")
        );
        assert_eq!(
            episode_rest("012/Internetpiraten").as_deref(),
            Some("internetpiraten")
        );
        assert_eq!(episode_rest("Paw Patrol (12)").as_deref(), Some(""));
        assert_eq!(episode_rest("Ohne Nummer"), None);
    }

    #[test]
    fn series_prefix_names_the_numbering() {
        assert_eq!(series_prefix("Folge 12: Das Rätsel").as_deref(), Some(""));
        assert_eq!(series_prefix("012/Internetpiraten").as_deref(), Some(""));
        assert_eq!(
            series_prefix("Benjamin Minis - Folge 8: Ein Osterei").as_deref(),
            Some("benjaminminis")
        );
        assert_eq!(
            series_prefix("Gute Nacht Geschichten - Folge 28: Teddy"),
            series_prefix("Gute-Nacht-Geschichten - Folge 29: Kindergarten")
        );
        assert_eq!(
            series_prefix("Kampf um Kartoffelbrei (Special) - Teil 4: Falle").as_deref(),
            Some("kampfumkartoffelbrei")
        );
        assert_eq!(
            series_prefix("Die Schule der magischen Tiere 12: Voll erwischt!").as_deref(),
            Some("dieschuledermagischentiere")
        );
        assert_eq!(
            series_prefix("Paw Patrol (12)").as_deref(),
            Some("pawpatrol")
        );
        assert_eq!(series_prefix("Ohne Nummer"), None);
    }

    #[test]
    fn normalized_drops_brackets_and_punctuation() {
        assert_eq!(
            normalized("Folge 12: Das Rätsel (Remastered)"),
            normalized("folge 12 – das rätsel")
        );
        assert_eq!(normalized("A [Deluxe] B"), "ab");
    }
}
