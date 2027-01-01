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

fn clean(text: &str) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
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
pub fn printed_part(credits: &[Credit]) -> Option<&Credit> {
    // Un titre peut contenir un nom d'instrument (« Concerto pour trompette ») : les gros
    // caractères sont écartés s'il y a mieux.
    let largest = credits.iter().map(|c| c.size).fold(0.0, f32::max);
    let named: Vec<&Credit> = credits.iter().filter(|c| names_part(&c.text)).collect();
    named
        .iter()
        .find(|c| c.size < largest * 0.95 && c.text.chars().count() < 40)
        .or_else(|| named.first())
        .copied()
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
    let link = words.iter().position(|w| {
        ["by", "par", "de"].contains(&w.to_lowercase().as_str()) || w.ends_with(':')
    })?;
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

/// « JAY DAWSON » devient « Jay Dawson ».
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

pub fn heading(score: &Element) -> Heading {
    let first: Vec<Credit> = credits(score).into_iter().filter(|c| c.page == 1).collect();
    let part = score
        .find(&["part-list", "score-part"])
        .and_then(|p| p.text_of("part-name"))
        .filter(|n| !PLACEHOLDERS.contains(&n.as_str()))
        .or_else(|| printed_part(&first).map(|c| c.text.clone()));

    // Auteurs : ce qui est écrit d'abord, puis ce que le moteur a deviné.
    let mut lines: Vec<(Option<String>, String)> = first
        .iter()
        .map(|c| (c.kind.clone(), c.text.clone()))
        .collect();
    if let Some(identification) = score.child("identification") {
        for creator in identification.all("creator") {
            if let Some(text) = clean(&creator.text()) {
                lines.push((creator.attr("type").map(str::to_owned), text));
            }
        }
    }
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
            if found[slot].is_none() && !name.is_empty() && !names_part(&name) {
                found[slot] = Some(name_case(&name));
            }
        } else if let Some(slot) = match kind.as_deref() {
            Some("composer") => Some(0),
            Some("arranger") => Some(1),
            _ => None,
        } && guessed[slot].is_none()
            && !names_part(text)
        {
            guessed[slot] = Some(text.clone());
        }
    }
    let [composer, arranger] = found;
    let [guessed_composer, guessed_arranger] = guessed;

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
        composer: composer
            .or(guessed_composer)
            .filter(|c| Some(c) != title.as_ref()),
        arranger: arranger.or(guessed_arranger),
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
            ("", "BAD ROMANCE", 24.0),
            ("composer", "Words and Music by", 9.0),
            ("composer", "STEFANI GERMANOTTA", 9.0),
            ("composer", "Arranged by Jay Dawson", 9.0),
        ]));
        assert_eq!(found.title.as_deref(), Some("BAD ROMANCE"));
        assert_eq!(found.part.as_deref(), Some("Clarinet 2"));
        assert_eq!(found.composer.as_deref(), Some("Stefani Germanotta"));
        assert_eq!(found.arranger.as_deref(), Some("Jay Dawson"));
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
