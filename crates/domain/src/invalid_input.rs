use serde::Serialize;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InputField {
    BookTitle,
    Author,
    BookDescription,
    Series,
    SeriesIndex,
    Tag,
    Publisher,
    PublicationDate,
    Language,
    Identifier,
    ShelfName,
    DeviceName,
    EmailAddress,
    SenderEmail,
    SmtpHost,
    SmtpPort,
    SmtpUsername,
    SmtpPassword,
}

impl InputField {
    fn label(self) -> &'static str {
        match self {
            Self::BookTitle => "Book title",
            Self::Author => "Author name",
            Self::BookDescription => "Book description",
            Self::Series => "Series",
            Self::SeriesIndex => "Series number",
            Self::Tag => "Tag",
            Self::Publisher => "Publisher",
            Self::PublicationDate => "Publication date",
            Self::Language => "Language",
            Self::Identifier => "Identifier",
            Self::ShelfName => "Shelf name",
            Self::DeviceName => "Device name",
            Self::EmailAddress => "Email address",
            Self::SenderEmail => "Sender email address",
            Self::SmtpHost => "SMTP host",
            Self::SmtpPort => "SMTP port",
            Self::SmtpUsername => "SMTP username",
            Self::SmtpPassword => "SMTP password",
        }
    }

    fn length_label(self) -> &'static str {
        match self {
            Self::Author => "Author byline",
            other => other.label(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputProblem {
    Empty,
    TooLong { max_chars: usize },
    ControlCharacters,
    Malformed { reason: &'static str },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidInput {
    pub field: InputField,
    pub problem: InputProblem,
}

impl InvalidInput {
    pub fn new(field: InputField, problem: InputProblem) -> Self {
        Self { field, problem }
    }

    pub fn for_field(self, field: InputField) -> Self {
        Self { field, ..self }
    }
}

impl fmt::Display for InvalidInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.problem {
            InputProblem::Empty => write!(f, "{} cannot be empty", self.field.label()),
            InputProblem::TooLong { max_chars } => {
                write!(
                    f,
                    "{} is longer than {max_chars} characters",
                    self.field.length_label()
                )
            }
            InputProblem::ControlCharacters => {
                write!(
                    f,
                    "{} cannot contain control characters",
                    self.field.label()
                )
            }
            InputProblem::Malformed { reason } => {
                write!(f, "{} is not valid: {reason}", self.field.label())
            }
        }
    }
}
