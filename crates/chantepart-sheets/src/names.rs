//! Ce qui est imprimé sur les pages : titre, auteurs, instrument et pupitre.
//!
//! Le moteur de lecture range dans les « crédits » du document les textes trouvés hors des
//! portées, avec leur page et la taille de leurs caractères. Il devine mal leur rôle : on le lit
//! plutôt dans le texte (« arr. P. Martin », « 2e Trompette »).

use chantepart_core::instrument::{self, Instrument};

use crate::xml::Element;

/// Noms que le moteur donne aux parties dont il n'a rien lu.
const PLACEHOLDERS: [&str; 5] = ["Voice", "Piano", "NoName", "Music", "Part"];

/// Minuscules, sans accents ni ponctuation, espaces simples.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => out.push('a'),
            'ç' => out.push('c'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            '♭' => out.push('b'),
            c if c.is_ascii_alphanumeric() => out.push(c),
            // Un accent isolé (caractère décomposé) ne sépare rien.
            '\u{300}'..='\u{36f}' => {}
            _ => out.push(' '),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Texte sans les poussières du scan, lues comme des points ou des tirets isolés.
fn clean(text: &str) -> Option<String> {
    let dust = |word: &&str| word.chars().all(|c| "_.,;:'’‘`´~|¨°·•".contains(c));
    let words: Vec<&str> = text.split_whitespace().filter(|w| !dust(w)).collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// Un même texte, imprimé sur plusieurs pages, n'est pas toujours lu pareil : chaque page prend
/// la lecture la plus proche de toutes les autres. `likeness` va de 0 à 1. Les noms des parties,
/// qui diffèrent vraiment, n'y changent pas.
pub fn agree(score: &mut Element, likeness: impl Fn(&str, &str) -> f32) {
    /// Ressemblance à partir de laquelle deux lectures sont celles d'un même texte.
    const SAME: f32 = 0.7;
    const LETTERS: usize = 6;
    let known: Vec<String> = credits(score)
        .into_iter()
        .map(|c| c.text)
        .filter(|t| t.chars().filter(|c| c.is_alphabetic()).count() >= LETTERS)
        .filter(|t| !names_part(t) && mend(t).is_none())
        // Un numéro distingue deux textes, sauf dans un tempo.
        .filter(|t| t.contains('=') || !t.contains(char::is_numeric))
        .collect();
    // Ressemblance de chaque lecture avec toutes les autres, la sienne comprise.
    let votes: Vec<f32> = known
        .iter()
        .map(|text| {
            let near = known.iter().map(|k| likeness(k, text));
            near.filter(|l| *l >= SAME).sum()
        })
        .collect();
    for credit in score.all_mut("credit") {
        for words in credit.all_mut("credit-words") {
            let own = clean(&words.text());
            let Some(own) = known.iter().position(|k| Some(k) == own.as_ref()) else {
                continue;
            };
            let best = (0..known.len())
                .filter(|i| likeness(&known[*i], &known[own]) >= SAME)
                .max_by(|a, b| votes[*a].total_cmp(&votes[*b]));
            if let Some(best) = best
                && votes[best] > votes[own] + 1e-3
            {
                words.set_text(known[best].as_str());
            }
        }
    }
}

/// Tonalité écrite dans un nom : « Sib », « en Mi♭ », « in F »…
fn tonality(name: &str) -> Option<i32> {
    const FORMS: [(i32, &[&str]); 4] = [
        (2, &["sib", "si b", "bb", "b b", "b flat", "si bemol"]),
        (9, &["mib", "mi b", "eb", "e b", "e flat", "mi bemol"]),
        (7, &["fa", "in f", "f"]),
        (0, &["ut", "do", "in c", "c"]),
    ];
    FORMS
        .iter()
        .find(|(_, forms)| forms.iter().any(|f| name.contains(&format!(" {f} "))))
        .map(|(t, _)| *t)
}

/// Reconnaît l'instrument d'un nom de partie (« 2e Trompette en Ut », « Sax. Alto »…).
pub fn find_instrument(label: &str) -> Option<&'static Instrument> {
    let name = format!(" {} ", normalize(label));
    let key = tonality(&name);
    let mut best: Option<((usize, bool), &Instrument)> = None;
    for candidate in instrument::all() {
        let longest = candidate
            .aliases
            .iter()
            .filter(|a| name.contains(&format!(" {a} ")) || name.contains(&format!(" {a}s ")))
            .map(String::len)
            .max();
        let Some(length) = longest else { continue };
        let score = (length, key == Some(candidate.transposition.rem_euclid(12)));
        // À égalité, le premier du catalogue : « trompette » seule est en si♭.
        if best.is_none_or(|(b, _)| score > b) {
            best = Some((score, candidate));
        }
    }
    best.map(|(_, i)| i)
}

/// Partie de percussions : elle ne se transpose pas.
pub fn is_percussion(label: &str) -> bool {
    const WORDS: [&str; 15] = [
        "percussion",
        "percussions",
        "caisse claire",
        "grosse caisse",
        "cymbales",
        "cymbale",
        "tambour",
        "tambours",
        "batterie",
        "drums",
        "drum",
        "drumset",
        "snare",
        "bass drum",
        "timbales",
    ];
    let name = format!(" {} ", normalize(label));
    WORDS.iter().any(|w| name.contains(&format!(" {w} ")))
}

/// Numéro de pupitre : « 2e Trompette », « Trompette Sib 2 », « Trompette II ».
pub fn desk(label: &str) -> Option<u8> {
    let name = normalize(label);
    let words: Vec<&str> = name.split(' ').collect();
    words.iter().find_map(|word| {
        let digits: String = word.chars().take_while(char::is_ascii_digit).collect();
        let rest = &word[digits.len()..];
        let ordinal = [
            "", "er", "re", "ere", "e", "eme", "nd", "nde", "st", "rd", "th",
        ];
        match (digits.parse::<u8>(), *word) {
            (Ok(n @ 1..=6), _) if ordinal.contains(&rest) => Some(n),
            (_, "i") => Some(1),
            (_, "ii") => Some(2),
            (_, "iii") => Some(3),
            (_, "iv") => Some(4),
            _ => None,
        }
    })
}

fn names_part(text: &str) -> bool {
    find_instrument(text).is_some() || is_percussion(text)
}

/// Un mot réduit à ses traits : un scan moyen confond « in », « m » et « nn », ou « e » et « c »,
/// mais pas un jambage et un rond.
fn strokes(word: &str) -> String {
    let drawn = |c: char| match c {
        'm' => "iii",
        'n' | 'u' | 'h' => "ii",
        'i' | 'l' | 'r' | 't' | 'f' | 'j' | '1' => "i",
        'e' | 'c' | 'o' | '0' => "c",
        _ => "",
    };
    word.chars()
        .flat_map(|c| match drawn(c) {
            "" => vec![c],
            drawn => drawn.chars().collect(),
        })
        .collect()
}

/// Corrige un nom d'instrument mal lu : « Clarmet 1 » est « Clarinet 1 ».
fn mend(text: &str) -> Option<String> {
    /// Un mot plus court ressemble à trop d'autres.
    const LETTERS: usize = 6;
    const ROUNDS: usize = 3;
    let like = |a: &str, b: &str| {
        let (a, b) = (strokes(a), strokes(b));
        let rounds = |drawn: &str| drawn.chars().filter(|c| *c != 'i').collect::<String>();
        // Jambages entre les ronds : on en manque un, ou on en voit un de trop.
        let stems =
            |drawn: &str| -> Vec<usize> { drawn.split(|c| c != 'i').map(str::len).collect() };
        let same = rounds(&a) == rounds(&b) && rounds(&a).len() >= ROUNDS;
        let gaps = || stems(&a).into_iter().zip(stems(&b));
        same && gaps().map(|(a, b)| a.abs_diff(b)).sum::<usize>() <= usize::from(b.len() >= 9)
    };
    let known = || {
        instrument::all()
            .iter()
            .flat_map(|i| &i.aliases)
            .flat_map(|a| a.split(' '))
            .filter(|w| w.len() >= LETTERS)
    };
    let mut mended = false;
    let words: Vec<String> = text
        .split_whitespace()
        .map(|word| {
            // Une poussière se lit comme une apostrophe, au milieu d'un mot.
            let plain = normalize(&word.replace(['\'', '\u{2018}', '\u{2019}', '"', '`'], ""));
            if plain.len() + 1 < LETTERS {
                return word.to_owned();
            }
            match known().find(|w| like(&plain, w)) {
                Some(name) => {
                    mended = true;
                    let (first, rest) = name.split_at(1);
                    first.to_uppercase() + rest
                }
                None => word.to_owned(),
            }
        })
        .collect();
    let text = words.join(" ");
    (mended && names_part(&text)).then_some(text)
}

/// Texte imprimé hors des portées.
#[derive(Debug, Clone, PartialEq)]
pub struct Credit {
    /// Page du document, à partir de 1.
    pub page: usize,
    /// Rôle deviné par le moteur, souvent absent.
    kind: Option<String>,
    pub text: String,
    /// Taille des caractères, 0 si elle n'est pas connue.
    pub size: f32,
}

/// Textes de toutes les pages, sans les numéros de mesure ou de page.
pub fn credits(score: &Element) -> Vec<Credit> {
    let mut out = Vec::new();
    for credit in score.all("credit") {
        let page = credit_page(credit);
        let kind = credit.text_of("credit-type");
        for words in credit.all("credit-words") {
            let Some(text) = clean(&words.text()) else {
                continue;
            };
            if !text.chars().any(char::is_alphabetic) {
                continue;
            }
            out.push(Credit {
                page,
                kind: kind.clone(),
                text,
                size: words
                    .attr("font-size")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0.0),
            });
        }
    }
    out
}

pub fn credit_page(credit: &Element) -> usize {
    credit
        .attr("page")
        .and_then(|p| p.parse().ok())
        .unwrap_or(1)
        .max(1)
}

/// Nom de la partie imprimé sur la page : le premier texte qui nomme un instrument.
pub fn printed_part(credits: &[Credit]) -> Option<String> {
    const LONGEST: usize = 40;
    // Un titre peut contenir un nom d'instrument (« Concerto pour trompette ») : les gros
    // caractères sont écartés s'il y a mieux.
    let largest = credits.iter().map(|c| c.size).fold(0.0, f32::max);
    // « percussion by T. Vial » nomme un auteur.
    let named: Vec<&Credit> = credits
        .iter()
        .filter(|c| names_part(&c.text) && stated_role(&c.text).is_none())
        .collect();
    let small = |c: &&Credit| c.size < largest * 0.95 && c.text.chars().count() < LONGEST;
    let clear = named.iter().copied().find(small);
    clear
        .map(|c| c.text.clone())
        .or_else(|| credits.iter().filter(small).find_map(|c| mend(&c.text)))
        .or_else(|| named.first().map(|c| c.text.clone()))
}

/// Plus gros texte de la page qui ne soit pas un nom d'instrument : le titre du morceau.
pub fn printed_title(credits: &[Credit]) -> Option<&Credit> {
    credits
        .iter()
        .filter(|c| {
            // Des taches lues comme des lettres peuvent être énormes.
            c.size > 0.0
                && legible(&c.text)
                && !is_indication(&c.text)
                && !names_part(&c.text)
                && stated_role(&c.text).is_none()
        })
        .fold(None, |best: Option<&Credit>, c| match best {
            Some(b) if b.size >= c.size => Some(b),
            _ => Some(c),
        })
}

/// Mouvement ou indication de jeu : « Allegro ma non troppo », « Tempo di marcia », « Solo ».
fn is_indication(text: &str) -> bool {
    const FIRST: [&str; 39] = [
        "accel",
        "adagio",
        "agitato",
        "allegretto",
        "allegro",
        "andante",
        "andantino",
        "anime",
        "brillante",
        "cantabile",
        "div",
        "dolce",
        "energico",
        "gai",
        "gaiement",
        "giocoso",
        "larghetto",
        "largo",
        "legato",
        "lent",
        "lentement",
        "lento",
        "maestoso",
        "marcato",
        "marziale",
        "modere",
        "moderato",
        "mouvement",
        "poco",
        "presto",
        "rapide",
        "rit",
        "rubato",
        "soli",
        "solo",
        "tempo",
        "tutti",
        "vif",
        "vivace",
    ];
    let name = normalize(text);
    text.contains('=') || name.split(' ').next().is_some_and(|w| FIRST.contains(&w))
}

/// Au moins trois lettres, et presque rien d'autre.
fn legible(text: &str) -> bool {
    let signs = text.chars().filter(|c| !c.is_whitespace()).count();
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    letters >= 3 && letters * 4 >= signs * 3
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Composer,
    Arranger,
    Lyricist,
    /// « percussion by X » : quelqu'un, mais pas un auteur que l'on retient.
    Other,
}

/// Rôle écrit dans une ligne, et le nom qui le suit : « arr. X », « Music by X ».
fn stated_role(text: &str) -> Option<(Role, String)> {
    let lower = text.to_lowercase();
    // « arr. X », « Trad. arr. X »
    if let Some(at) = lower.match_indices("arr").map(|(i, _)| i).find(|i| {
        let before = lower[..*i].chars().next_back();
        let after = lower[i + 3..].chars().next();
        !before.is_some_and(char::is_alphabetic) && matches!(after, Some('.' | ':' | ' ') | None)
    }) {
        // Mettre en minuscules peut décaler certains alphabets : on vérifie la coupe.
        let rest = text.get(at + 3..).unwrap_or_default();
        return Some((
            Role::Arranger,
            rest.trim_start_matches(['.', ':', ' ']).trim().to_owned(),
        ));
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let link = words
        .iter()
        .position(|w| ["by", "par", "de"].contains(&w.to_lowercase().as_str()) || w.ends_with(':'));
    // Le « by » de « Words and Music by » échappe parfois à la lecture.
    const ALONE: [&str; 4] = ["words and music", "music", "paroles et musique", "musique"];
    let link = match link {
        Some(link) => link,
        None if ALONE.contains(&normalize(text).as_str()) => words.len() - 1,
        None => return None,
    };
    let name = words[link + 1..].join(" ");
    let role = normalize(&words[..=link].join(" "));
    const KEYS: [(Role, &[&str]); 3] = [
        (
            Role::Arranger,
            &["arrang", "orchestr", "adapt", "transcri", "harmoni"],
        ),
        (
            Role::Composer,
            &["music", "musique", "compos", "written", "ecrit"],
        ),
        (Role::Lyricist, &["lyric", "words", "paroles", "texte"]),
    ];
    let known = KEYS
        .iter()
        .find(|(_, keys)| keys.iter().any(|k| role.contains(k)))
        .map(|(role, _)| *role);
    match known {
        Some(role) => Some((role, name)),
        None if words[link].eq_ignore_ascii_case("by") => Some((Role::Other, name)),
        // « Marche de la Fanfare » n'annonce personne.
        None => None,
    }
}

/// « LOU MARCHAL » devient « Lou Marchal ».
fn name_case(name: &str) -> String {
    let letters = name.chars().filter(|c| c.is_alphabetic());
    let capitals = letters.clone().filter(|c| c.is_uppercase()).count();
    if capitals * 2 <= letters.count() {
        return name.to_owned();
    }
    let mut start = true;
    name.chars()
        .flat_map(|c| {
            let first = std::mem::replace(&mut start, !c.is_alphabetic());
            let out: Vec<char> = if first {
                c.to_uppercase().collect()
            } else {
                c.to_lowercase().collect()
            };
            out
        })
        .collect()
}

/// Ce que l'on sait d'une partie.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Heading {
    pub title: Option<String>,
    pub composer: Option<String>,
    pub arranger: Option<String>,
    /// Nom de la partie, tel qu'il est imprimé.
    pub part: Option<String>,
}

impl Heading {
    /// Le meilleur de plusieurs exemplaires d'une même partie : la lecture la plus courante, et
    /// le nom d'auteur le plus complet.
    pub fn best(copies: &[Self]) -> Self {
        type Field = fn(&Heading) -> &Option<String>;
        let pick = |field: Field, complete: bool| {
            let read: Vec<&String> = copies.iter().filter_map(|c| field(c).as_ref()).collect();
            let weight = |text: &String| {
                let votes = read.iter().filter(|t| **t == text).count();
                (votes, if complete { text.chars().count() } else { 0 })
            };
            // À égalité, le premier exemplaire.
            read.iter()
                .rev()
                .max_by_key(|t| weight(t))
                .map(|t| (*t).clone())
        };
        Self {
            title: pick(|h| &h.title, false),
            composer: pick(|h| &h.composer, true),
            arranger: pick(|h| &h.arranger, true),
            part: pick(|h| &h.part, false),
        }
    }
}

/// Ligne de l'en-tête, avec le rôle deviné par le moteur.
type Line = (Option<String>, String);

/// Compositeur et arrangeur : ce qui est écrit d'abord, puis ce que le moteur a deviné.
fn authors(lines: &[Line]) -> [Option<String>; 2] {
    let is_part = |text: &str| names_part(text) || mend(text).is_some();
    let lines: Vec<&Line> = lines.iter().filter(|(_, text)| !is_part(text)).collect();
    let mut found: [Option<String>; 2] = [None, None];
    let mut guessed: [Option<String>; 2] = [None, None];
    let mut below = false;
    for (i, (kind, text)) in lines.iter().enumerate() {
        if std::mem::take(&mut below) {
            continue;
        }
        if let Some((role, mut name)) = stated_role(text) {
            // « Words and Music by » a son nom sur la ligne suivante.
            if name.is_empty()
                && let Some((_, next)) = lines.get(i + 1)
                && stated_role(next).is_none()
            {
                name.clone_from(next);
                below = true;
            }
            let slot = match role {
                Role::Composer => 0,
                Role::Arranger => 1,
                Role::Lyricist | Role::Other => continue,
            };
            if found[slot].is_none() && !name.is_empty() && !is_part(&name) {
                found[slot] = Some(name_case(&name));
            }
        } else if let Some(slot) = match kind.as_deref() {
            Some("composer") => Some(0),
            Some("arranger") => Some(1),
            _ => None,
        } && guessed[slot].is_none()
        {
            guessed[slot] = Some(text.clone());
        }
    }
    let [composer, arranger] = found;
    let [other_composer, other_arranger] = guessed;
    [composer.or(other_composer), arranger.or(other_arranger)]
}

pub fn heading(score: &Element) -> Heading {
    let first: Vec<Credit> = credits(score).into_iter().filter(|c| c.page == 1).collect();
    let part = score
        .find(&["part-list", "score-part"])
        .and_then(|p| p.text_of("part-name"))
        .filter(|n| !PLACEHOLDERS.contains(&n.as_str()))
        .or_else(|| printed_part(&first));

    let lines: Vec<Line> = first
        .iter()
        .map(|c| (c.kind.clone(), c.text.clone()))
        .collect();
    let mut stated = authors(&lines);
    if let Some(identification) = score.child("identification") {
        // Écrit par le moteur d'après la première page du fichier : moins sûr que la page même.
        let lines: Vec<Line> = identification
            .all("creator")
            .filter_map(|c| Some((c.attr("type").map(str::to_owned), clean(&c.text())?)))
            .collect();
        for (name, other) in stated.iter_mut().zip(authors(&lines)) {
            *name = name.take().or(other);
        }
    }
    let [composer, arranger] = stated;

    // Un titre serré contre la première portée passe pour une indication de jeu.
    let mut words = Vec::new();
    if let Some(measure) = score.find(&["part", "measure"]) {
        measure.walk(&mut |e| {
            if e.name == "words"
                && let Some(text) = clean(&e.text())
            {
                let size = e.attr("font-size").and_then(|s| s.parse().ok());
                words.push(Credit {
                    page: 1,
                    kind: None,
                    text,
                    size: size.unwrap_or(0.0),
                });
            }
        });
    }
    words.retain(|w| w.size >= 12.0);

    let title = printed_title(&first)
        .or_else(|| printed_title(&words))
        .map(|c| c.text.clone())
        .or_else(|| {
            score
                .find(&["work", "work-title"])
                .and_then(|t| clean(&t.text()))
        })
        .or_else(|| score.text_of("movement-title").and_then(|t| clean(&t)))
        .or_else(|| {
            first
                .iter()
                .find(|c| c.kind.as_deref() == Some("title"))
                .map(|c| c.text.clone())
        });
    Heading {
        composer: composer.filter(|c| Some(c) != title.as_ref()),
        arranger,
        title,
        part,
    }
}

/// « marche_des-etoiles.pdf » → « Marche des etoiles ».
pub fn title_from_file(name: &str) -> Option<String> {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let text = clean(&stem.replace(['_', '-'], " "))?;
    let mut chars = text.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnait_les_instruments() {
        for (label, id) in [
            ("2e Trompette en Ut", "trompette-ut"),
            ("Trompette Sib 2", "trompette-sib"),
            ("TROMPETTE", "trompette-sib"),
            ("Bb Clarinet 1", "clarinette-sib"),
            ("1ère Clarinette", "clarinette-sib"),
            ("Petite Clarinette Mi♭", "clarinette-mib"),
            ("Clarinette Mib", "clarinette-mib"),
            ("Clarinettes 3", "clarinette-sib"),
            ("Sax. Alto", "saxophone-alto"),
            ("Alto Sax 1", "saxophone-alto"),
            ("Saxophone baryton", "saxophone-baryton"),
            ("Baryton Sib", "euphonium-sib"),
            ("Tpt", "trompette-sib"),
            ("Trombone en Ut", "trombone"),
            ("Trombone Sib", "trombone-sib"),
            ("Cor en Fa", "cor-en-fa"),
            ("Cor Mib", "cor-mib"),
            ("Flûte traversière", "flute"),
            ("Piccolo", "piccolo"),
            ("Contrebasse Sib", "contrebasse-sib"),
            ("Soubassophone", "soubassophone"),
        ] {
            let found = find_instrument(label).map(|i| i.id.as_str());
            assert_eq!(found, Some(id), "{label}");
        }
        for label in ["Marche des Étoiles", "Corsica", "Flutiste", ""] {
            assert!(find_instrument(label).is_none(), "{label}");
        }
        assert!(is_percussion("Caisse claire") && !is_percussion("Trompette"));
    }

    #[test]
    fn corrige_les_noms_mal_lus() {
        for (read, real) in [
            ("Clarmet 1", "Clarinet 1"),
            ("Clannet 2", "Clarinet 2"),
            ("ClaI\u{2018}lIIEÎ 1", "Clarinet 1"),
            ("2e Trornpette", "2e Trompette"),
            ("Sax0phone alto", "Saxophone alto"),
        ] {
            assert_eq!(mend(read).as_deref(), Some(real), "{read}");
        }
        for other in [
            "Clarinet 1",
            "Claimed",
            "Antoine Bellefeuille",
            "BEAU RIVAGE",
            "International Copyright Secured",
            "Words and Music by",
        ] {
            let text = mend(other);
            assert!(
                text.is_none() || text.as_deref() == Some(other),
                "{other} : {text:?}"
            );
        }
    }

    #[test]
    fn reconnait_ses_propres_noms_dans_chaque_langue() {
        for own in instrument::all() {
            for label in [&own.name.fr, &own.name.en] {
                // En fanfare, « Alto » seul est un saxophone.
                if label == "Alto" {
                    continue;
                }
                let found = find_instrument(label).map(|i| i.id.as_str());
                assert_eq!(found, Some(own.id.as_str()), "{label}");
            }
        }
    }

    #[test]
    fn lit_les_pupitres() {
        for (label, number) in [
            ("2e Trompette", Some(2)),
            ("Trompette Sib 3", Some(3)),
            ("Trompette II", Some(2)),
            ("1ère clarinette", Some(1)),
            ("Flûte", None),
            ("Trompette 1812", None),
        ] {
            assert_eq!(desk(label), number, "{label}");
        }
    }

    fn page(texts: &[(&str, &str, f32)]) -> Element {
        let mut score = Element::new("score-partwise");
        for (kind, text, size) in texts {
            let mut credit = Element::new("credit");
            credit.set_attr("page", "1");
            if !kind.is_empty() {
                credit.push(Element::with_text("credit-type", *kind));
            }
            let mut words = Element::with_text("credit-words", *text);
            words.set_attr("font-size", size.to_string());
            credit.push(words);
            score.push(credit);
        }
        score
    }

    #[test]
    fn lit_l_en_tete() {
        let found = heading(&page(&[
            ("", "12", 9.0),
            ("composer", "Clarinet 2", 12.0),
            ("", "BEAU RIVAGE", 24.0),
            ("composer", "Words and Music by", 9.0),
            ("composer", "ANTOINE BELLEFEUILLE", 9.0),
            ("composer", "Arranged by Lou Marchal", 9.0),
        ]));
        assert_eq!(found.title.as_deref(), Some("BEAU RIVAGE"));
        assert_eq!(found.part.as_deref(), Some("Clarinet 2"));
        assert_eq!(found.composer.as_deref(), Some("Antoine Bellefeuille"));
        assert_eq!(found.arranger.as_deref(), Some("Lou Marchal"));
    }

    #[test]
    fn complete_un_en_tete_mal_lu() {
        let first = page(&[
            ("", "BEAU RIVAGE", 27.0),
            ("composer", "Words and Music", 13.0),
            ("", "ClaI\u{2018}lIIEÎ . _. 1", 16.0),
            ("composer", "Antoine Bellefeuille and Basile Roche", 13.0),
            ("composer", "percussion by Tom Vial", 9.0),
        ]);
        let second = page(&[
            ("", "BE. U RI AGE _", 27.0),
            ("lyricist", "Clarmet 1", 18.0),
            ("composer", "and Bas1le", 13.0),
        ]);
        let (first, second) = (heading(&first), heading(&second));
        assert_eq!(first.part.as_deref(), Some("Clarinet 1"));
        assert_eq!(
            first.composer.as_deref(),
            Some("Antoine Bellefeuille and Basile Roche")
        );
        assert_eq!(second.title.as_deref(), Some("BE. U RI AGE"));
        assert_eq!(second.part, first.part);
        assert_eq!(
            Heading::best(&[second, first.clone()]).composer,
            first.composer
        );
        assert_eq!(Heading::best(&[]), Heading::default());
    }

    #[test]
    fn la_lecture_la_plus_courante_l_emporte() {
        let credit = |n: usize, text: &str| {
            format!("<credit page=\"{n}\"><credit-words>{text}</credit-words></credit>")
        };
        let texts = [
            "BEAU RIVAGE",
            "BE. U RI AGE",
            "BEAU RIVAGE",
            "Clarinet 1",
            "Clarinet 2",
        ];
        let all: String = (1..).zip(texts).map(|(n, t)| credit(n, t)).collect();
        let mut score =
            crate::xml::parse(&format!("<score-partwise>{all}</score-partwise>")).unwrap();
        agree(&mut score, |a, b| if a == b { 1.0 } else { 0.8 });
        let read: Vec<String> = credits(&score).into_iter().map(|c| c.text).collect();
        assert_eq!(read[1], "BEAU RIVAGE");
        assert_eq!(read[3..], texts[3..]);
    }

    #[test]
    fn ne_prend_pas_un_titre_pour_un_auteur() {
        let found = heading(&page(&[
            ("title", "Marche de la Fanfare", 22.0),
            ("composer", "Trompette Sib 2", 11.0),
            ("", "Trad. arr. P. Martin", 10.0),
        ]));
        assert_eq!(found.title.as_deref(), Some("Marche de la Fanfare"));
        assert_eq!(found.composer, None);
        assert_eq!(found.arranger.as_deref(), Some("P. Martin"));
        assert_eq!(heading(&Element::new("score-partwise")), Heading::default());
    }

    #[test]
    fn titre_du_fichier() {
        assert_eq!(
            title_from_file("la_marche-des étoiles.pdf").as_deref(),
            Some("La marche des étoiles")
        );
        assert_eq!(title_from_file(".pdf"), None);
    }
}
