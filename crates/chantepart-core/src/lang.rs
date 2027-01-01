//! Langues de l'application, et textes écrits dans chacune.
//!
//! Tout ce que l'utilisateur peut lire est un [`Text`] : l'interface choisit la langue au moment de
//! l'afficher, et peut en changer à tout instant.

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    Fr,
    En,
}

impl Lang {
    /// Code de la langue, que relit [`Lang::of`].
    pub fn code(self) -> &'static str {
        match self {
            Self::Fr => "fr",
            Self::En => "en",
        }
    }

    /// Langue qui convient à un réglage du système : « fr-BE », « fr_FR.UTF-8 », « de »…
    pub fn of(locale: &str) -> Self {
        let code = locale.split(['-', '_', '.']).next().unwrap_or_default();
        if code.eq_ignore_ascii_case("fr") {
            Self::Fr
        } else {
            Self::En
        }
    }
}

/// Un même texte dans chaque langue. Se construit avec [`text!`](crate::text).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Text<S = String> {
    pub fr: S,
    pub en: S,
}

impl Text {
    /// Détail technique, venu du système ou d'une bibliothèque : il ne se traduit pas.
    pub fn raw(detail: impl std::fmt::Display) -> Self {
        let detail = detail.to_string();
        Self {
            fr: detail.clone(),
            en: detail,
        }
    }
}

impl<S: AsRef<str>> Text<S> {
    pub fn get(&self, lang: Lang) -> &str {
        match lang {
            Lang::Fr => self.fr.as_ref(),
            Lang::En => self.en.as_ref(),
        }
    }
}

/// Les projets enregistrés avant la traduction n'ont qu'un texte.
impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Saved {
            One(String),
            Each { fr: String, en: String },
        }
        Ok(match Saved::deserialize(source)? {
            Saved::One(text) => Self::raw(text),
            Saved::Each { fr, en } => Self { fr, en },
        })
    }
}

/// Texte en français puis en anglais, avec les mêmes valeurs insérées que `format!`.
#[macro_export]
macro_rules! text {
    ($fr:literal, $en:literal $(, $value:expr)* $(,)?) => {
        $crate::lang::Text {
            fr: format!($fr $(, $value)*),
            en: format!($en $(, $value)*),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn langue_du_systeme() {
        for locale in ["fr", "fr-FR", "fr_BE.UTF-8", "FR"] {
            assert_eq!(Lang::of(locale), Lang::Fr, "{locale}");
        }
        for locale in ["en-US", "de-DE", "C", "", "fry"] {
            assert_eq!(Lang::of(locale), Lang::En, "{locale}");
        }
    }

    #[test]
    fn un_texte_par_langue() {
        let bar = 4;
        let text = text!("mesure {bar}, {}", "measure {bar}, {}", "♭");
        assert_eq!(text.get(Lang::Fr), "mesure 4, ♭");
        assert_eq!(text.get(Lang::En), "measure 4, ♭");
        let json = serde_json::to_string(&text).unwrap();
        assert_eq!(serde_json::from_str::<Text>(&json).unwrap(), text);
        let old: Text = serde_json::from_str("\"ancien\"").unwrap();
        assert_eq!(old, Text::raw("ancien"));
    }
}
