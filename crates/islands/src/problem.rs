use crate::lang::Lang;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputField {
    BookTitle,
    Author,
    BookDescription,
    DeviceName,
    EmailAddress,
    SenderEmail,
    SmtpHost,
    SmtpPort,
    SmtpUsername,
    SmtpPassword,
    Series,
    SeriesIndex,
    Tag,
    Publisher,
    PublicationDate,
    Language,
    Identifier,
    ShelfName,
}

pub fn author_or_none(lang: Lang, author: &str) -> &str {
    if author.is_empty() {
        lang.pick("Sans auteur", "No author")
    } else {
        author
    }
}

impl InputField {
    pub fn name(self, lang: Lang) -> &'static str {
        match self {
            Self::BookTitle => lang.pick("titre", "title"),
            Self::Author => lang.pick("auteur", "author"),
            Self::BookDescription => lang.pick("résumé", "summary"),
            Self::DeviceName => lang.pick("nom de la liseuse", "e-reader name"),
            Self::EmailAddress => lang.pick("adresse e-mail", "email address"),
            Self::SenderEmail => lang.pick("adresse e-mail d'expédition", "sender email address"),
            Self::SmtpHost => lang.pick("serveur SMTP", "SMTP server"),
            Self::SmtpPort => lang.pick("port SMTP", "SMTP port"),
            Self::SmtpUsername => lang.pick("identifiant SMTP", "SMTP username"),
            Self::SmtpPassword => lang.pick("mot de passe SMTP", "SMTP password"),
            Self::Series => lang.pick("série", "series"),
            Self::SeriesIndex => lang.pick("numéro dans la série", "series number"),
            Self::Tag => lang.pick("tag", "tag"),
            Self::Publisher => lang.pick("éditeur", "publisher"),
            Self::PublicationDate => lang.pick("date de publication", "publication date"),
            Self::Language => lang.pick("langue", "language"),
            Self::Identifier => lang.pick("ISBN", "ISBN"),
            Self::ShelfName => lang.pick("nom de l'étagère", "shelf name"),
        }
    }

    fn with_article(self, lang: Lang) -> String {
        let name = self.name(lang);
        match lang {
            Lang::En => format!("the {name}"),
            Lang::Fr if name.starts_with(['a', 'e', 'é', 'i', 'o', 'u']) => format!("l'{name}"),
            Lang::Fr if matches!(self, Self::Series | Self::PublicationDate | Self::Language) => {
                format!("la {name}")
            }
            Lang::Fr => format!("le {name}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "problem", rename_all = "snake_case")]
pub enum InputProblem {
    Empty,
    TooLong { limit: usize },
    ControlCharacters,
    Malformed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvalidInput {
    pub field: InputField,
    #[serde(flatten)]
    pub problem: InputProblem,
}

impl InvalidInput {
    pub fn describe(self, lang: Lang) -> String {
        let subject = self.field.with_article(lang);
        let name = self.field.name(lang);
        match (lang, self.problem) {
            (Lang::Fr, InputProblem::Empty) => format!("le champ {name} est obligatoire."),
            (Lang::En, InputProblem::Empty) => format!("the {name} field is required."),
            (Lang::Fr, InputProblem::TooLong { limit }) => {
                format!("{subject} dépasse {limit} caractères.")
            }
            (Lang::En, InputProblem::TooLong { limit }) => {
                format!("{subject} is longer than {limit} characters.")
            }
            (Lang::Fr, InputProblem::ControlCharacters) => {
                format!("{subject} contient des caractères de contrôle, qui ne sont pas autorisés.")
            }
            (Lang::En, InputProblem::ControlCharacters) => {
                format!("{subject} contains control characters, which are not allowed.")
            }
            (Lang::Fr, InputProblem::Malformed) => format!("{subject} n'est pas valide."),
            (Lang::En, InputProblem::Malformed) => format!("{subject} is not valid."),
        }
    }

    pub fn rejected_save(self, lang: Lang) -> String {
        format!(
            "{}{}",
            lang.pick("Enregistrement impossible : ", "Could not save: "),
            self.describe(lang)
        )
    }
}

pub fn refusal_for_status(lang: Lang, status: u16) -> Option<&'static str> {
    let message = match status {
        404 | 410 => lang.pick("cet élément n'existe plus.", "this item no longer exists."),
        409 => lang.pick("cet élément existe déjà.", "this item already exists."),
        413 => lang.pick(
            "le contenu envoyé est trop volumineux.",
            "the content sent is too large.",
        ),
        422 => lang.pick(
            "le fichier ne peut pas être lu.",
            "the file cannot be read.",
        ),
        429 | 503 => lang.pick(
            "le serveur est occupé, réessayez dans quelques secondes.",
            "the server is busy, try again in a few seconds.",
        ),
        502 => lang.pick(
            "le serveur d'e-mail a refusé l'envoi ou ne répond pas.",
            "the email server refused the message or did not answer.",
        ),
        401 => lang.pick(
            "votre session a expiré, reconnectez-vous.",
            "your session has expired, sign in again.",
        ),
        403 => lang.pick(
            "cette action n'est pas autorisée.",
            "this action is not allowed.",
        ),
        _ => return None,
    };
    Some(message)
}
