use crate::components::catalog_nav::ScopeFilter;
use axum::extract::FromRequestParts;
use axum::http::header::{ACCEPT_LANGUAGE, COOKIE};
use axum::http::request::Parts;
use domain::{MAX_AUTHOR_BYLINE_CHARS, MAX_BOOK_DESCRIPTION_CHARS, MAX_BOOK_TITLE_CHARS};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportProblem {
    PathImportDisabled,
    OutsideImportRoot,
    NotFound,
    NotACalibreLibrary,
    TooLarge,
    Refused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    Fr,
    En,
}

impl Language {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Fr => "fr",
            Self::En => "en",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let clean = code.trim().to_ascii_lowercase();
        if clean.starts_with("en") {
            Some(Self::En)
        } else if clean.starts_with("fr") {
            Some(Self::Fr)
        } else {
            None
        }
    }

    pub fn toggle(&self) -> Self {
        match self {
            Self::Fr => Self::En,
            Self::En => Self::Fr,
        }
    }

    pub fn toggle_label(&self) -> &'static str {
        match self {
            Self::Fr => "EN",
            Self::En => "FR",
        }
    }

    pub fn upload_problem(&self, problem: crate::components::form_notice::UploadProblem) -> String {
        use crate::components::form_notice::UploadProblem;
        let message = match (self, problem) {
            (Self::Fr, UploadProblem::Duplicate) => "Ce fichier est déjà dans la bibliothèque : rien n'a été ajouté.",
            (Self::En, UploadProblem::Duplicate) => "This file is already in the library: nothing was added.",
            (Self::Fr, UploadProblem::Unreadable) => "Ce fichier n'a pas pu être lu : il est corrompu ou protégé. Rien n'a été ajouté.",
            (Self::En, UploadProblem::Unreadable) => "This file could not be read: it is damaged or protected. Nothing was added.",
            (Self::Fr, UploadProblem::Unsupported) => "Format non pris en charge : seuls les fichiers EPUB et PDF sont acceptés.",
            (Self::En, UploadProblem::Unsupported) => "Unsupported format: only EPUB and PDF files are accepted.",
            (Self::Fr, UploadProblem::Invalid) => "Le fichier envoyé est invalide : rien n'a été ajouté.",
            (Self::En, UploadProblem::Invalid) => "The uploaded file is invalid: nothing was added.",
            (Self::Fr, UploadProblem::UnusableMetadata) => {
                return format!(
                    "Ce livre ne peut pas être ajouté : son titre, son auteur ou son résumé est trop long ou contient des caractères de contrôle. Limites : {MAX_BOOK_TITLE_CHARS} caractères pour le titre, {MAX_AUTHOR_BYLINE_CHARS} pour l'auteur et {MAX_BOOK_DESCRIPTION_CHARS} pour le résumé. Rien n'a été ajouté."
                )
            }
            (Self::En, UploadProblem::UnusableMetadata) => {
                return format!(
                    "This book cannot be added: its title, author or summary is too long or holds control characters. Limits: {MAX_BOOK_TITLE_CHARS} characters for the title, {MAX_AUTHOR_BYLINE_CHARS} for the author and {MAX_BOOK_DESCRIPTION_CHARS} for the summary. Nothing was added."
                )
            }
        };
        message.to_string()
    }

    pub fn catalog_notice(
        &self,
        notice: crate::components::form_notice::CatalogNotice,
    ) -> &'static str {
        use crate::components::form_notice::CatalogNotice;
        match (self, notice) {
            (Self::Fr, CatalogNotice::BookDeleted) => "Le livre a été supprimé de la bibliothèque.",
            (Self::En, CatalogNotice::BookDeleted) => "Book removed from the library.",
        }
    }

    pub fn form_rejected(&self) -> &'static str {
        match self {
            Self::Fr => "Enregistrement impossible : une valeur du formulaire a été refusée. Vérifiez les champs et réessayez.",
            Self::En => "Could not save: a value in the form was refused. Check the fields and try again.",
        }
    }

    pub fn import_failed(&self, problem: ImportProblem) -> String {
        let reason = match (self, problem) {
            (Self::Fr, ImportProblem::PathImportDisabled) => "l'import depuis un dossier du serveur est désactivé sur ce serveur.",
            (Self::En, ImportProblem::PathImportDisabled) => "importing from a server folder is turned off on this server.",
            (Self::Fr, ImportProblem::OutsideImportRoot) => "ce chemin est en dehors du dossier d'import autorisé.",
            (Self::En, ImportProblem::OutsideImportRoot) => "this path is outside the allowed import folder.",
            (Self::Fr, ImportProblem::NotFound) => "aucune bibliothèque Calibre (metadata.db) n'a été trouvée à ce chemin.",
            (Self::En, ImportProblem::NotFound) => "no Calibre library (metadata.db) was found at this path.",
            (Self::Fr, ImportProblem::NotACalibreLibrary) => "ce fichier n'est pas une bibliothèque Calibre lisible (metadata.db ou archive .zip de la bibliothèque).",
            (Self::En, ImportProblem::NotACalibreLibrary) => "this file is not a readable Calibre library (metadata.db or a .zip archive of the library).",
            (Self::Fr, ImportProblem::TooLarge) => "le fichier envoyé est trop volumineux.",
            (Self::En, ImportProblem::TooLarge) => "the uploaded file is too large.",
            (Self::Fr, ImportProblem::Refused) => "la demande a été refusée. Vérifiez le fichier ou le chemin et réessayez.",
            (Self::En, ImportProblem::Refused) => "the request was refused. Check the file or path and try again.",
        };
        match self {
            Self::Fr => format!("Import impossible : {reason}"),
            Self::En => format!("Import failed: {reason}"),
        }
    }

    pub fn form_incomplete(&self) -> &'static str {
        match self {
            Self::Fr => {
                "Enregistrement impossible : un champ obligatoire est manquant ou invalide."
            }
            Self::En => "Could not save: a required field is missing or invalid.",
        }
    }

    pub fn smtp_port_invalid(&self) -> &'static str {
        match self {
            Self::Fr => "Enregistrement impossible : le port SMTP doit être un nombre entre 1 et 65535, et tous les champs obligatoires doivent être remplis.",
            Self::En => "Could not save: the SMTP port must be a number between 1 and 65535, and every required field must be filled in.",
        }
    }

    pub fn switch_language_aria(&self) -> &'static str {
        match self {
            Self::Fr => "Passer en anglais",
            Self::En => "Switch to French",
        }
    }

    pub fn badge(&self) -> &'static str {
        match self {
            Self::Fr => "FR",
            Self::En => "EN",
        }
    }

    pub fn brand(&self) -> &'static str {
        match self {
            Self::Fr => "Bibliothèque",
            Self::En => "Library",
        }
    }

    pub fn theme(&self) -> &'static str {
        match self {
            Self::Fr => "Thème",
            Self::En => "Theme",
        }
    }

    pub fn reader_frame_error(&self, status: axum::http::StatusCode) -> &'static str {
        use axum::http::StatusCode;
        match (self, status) {
            (Self::Fr, StatusCode::NOT_FOUND | StatusCode::GONE) => {
                "Ce chapitre est introuvable dans ce livre."
            }
            (Self::En, StatusCode::NOT_FOUND | StatusCode::GONE) => {
                "This chapter cannot be found in the book."
            }
            (Self::Fr, StatusCode::UNPROCESSABLE_ENTITY) => {
                "Ce chapitre ne peut pas être lu dans ce livre."
            }
            (Self::En, StatusCode::UNPROCESSABLE_ENTITY) => {
                "This chapter cannot be read from the book."
            }
            (Self::Fr, StatusCode::PAYLOAD_TOO_LARGE) => {
                "Ce chapitre est trop volumineux pour la liseuse."
            }
            (Self::En, StatusCode::PAYLOAD_TOO_LARGE) => {
                "This chapter is too large for the reader."
            }
            (Self::Fr, StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE) => {
                "La liseuse est occupée : réessayez dans quelques secondes."
            }
            (Self::En, StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE) => {
                "The reader is busy: try again in a few seconds."
            }
            (Self::Fr, StatusCode::UNAUTHORIZED) => {
                "Votre session a expiré : reconnectez-vous pour continuer la lecture."
            }
            (Self::En, StatusCode::UNAUTHORIZED) => {
                "Your session has expired: sign in again to keep reading."
            }
            (Self::Fr, StatusCode::FORBIDDEN) => {
                "Ce lien de lecture a expiré ou n'est pas autorisé : rechargez la page."
            }
            (Self::En, StatusCode::FORBIDDEN) => {
                "This reading link has expired or is not allowed: reload the page."
            }
            (Self::Fr, status) if status.is_server_error() => {
                "Le serveur a rencontré une erreur en ouvrant ce chapitre."
            }
            (Self::En, status) if status.is_server_error() => {
                "The server hit an error while opening this chapter."
            }
            (Self::Fr, _) => "Cette adresse de lecture n'est pas valide.",
            (Self::En, _) => "This reading address is not valid.",
        }
    }

    pub fn reader_frame_hint(&self) -> &'static str {
        match self {
            Self::Fr => "Utilisez Précédent ou Suivant pour continuer la lecture.",
            Self::En => "Use Previous or Next to keep reading.",
        }
    }

    pub fn message_locale(&self) -> domain::MessageLocale {
        match self {
            Self::Fr => domain::MessageLocale::French,
            Self::En => domain::MessageLocale::English,
        }
    }

    pub fn island_lang(&self) -> islands::Lang {
        match self {
            Self::Fr => islands::Lang::Fr,
            Self::En => islands::Lang::En,
        }
    }

    pub fn settings(&self) -> &'static str {
        match self {
            Self::Fr => "Paramètres",
            Self::En => "Settings",
        }
    }

    pub fn login(&self) -> &'static str {
        match self {
            Self::Fr => "Connexion",
            Self::En => "Login",
        }
    }

    pub fn filter_all(&self) -> &'static str {
        match self {
            Self::Fr => "Tous",
            Self::En => "All",
        }
    }

    pub fn sort_recent(&self) -> &'static str {
        match self {
            Self::Fr => "Récents",
            Self::En => "Recent",
        }
    }

    pub fn sort_title_asc(&self) -> &'static str {
        match self {
            Self::Fr => "Titre (A-Z)",
            Self::En => "Title (A-Z)",
        }
    }

    pub fn sort_title_desc(&self) -> &'static str {
        match self {
            Self::Fr => "Titre (Z-A)",
            Self::En => "Title (Z-A)",
        }
    }

    pub fn sort_author_asc(&self) -> &'static str {
        match self {
            Self::Fr => "Auteur (A-Z)",
            Self::En => "Author (A-Z)",
        }
    }

    pub fn filter_label(&self, filter: ScopeFilter) -> &'static str {
        match (self, filter) {
            (Self::Fr, ScopeFilter::Author) => "Auteur",
            (Self::En, ScopeFilter::Author) => "Author",
            (Self::Fr, ScopeFilter::Series) => "Série",
            (Self::En, ScopeFilter::Series) => "Series",
            (_, ScopeFilter::Tag) => "Tag",
            (Self::Fr, ScopeFilter::Language) => "Langue",
            (Self::En, ScopeFilter::Language) => "Language",
            (Self::Fr, ScopeFilter::Publisher) => "Éditeur",
            (Self::En, ScopeFilter::Publisher) => "Publisher",
            (Self::Fr, ScopeFilter::Shelf) => "Étagère",
            (Self::En, ScopeFilter::Shelf) => "Shelf",
        }
    }

    pub fn active_filters(&self) -> &'static str {
        match self {
            Self::Fr => "Filtres actifs",
            Self::En => "Active filters",
        }
    }

    pub fn remove_filter_aria(&self, value: &str) -> String {
        match self {
            Self::Fr => format!("Retirer le filtre « {value} »"),
            Self::En => format!("Remove the “{value}” filter"),
        }
    }

    pub fn sort_series_index(&self) -> &'static str {
        match self {
            Self::Fr => "Numéro",
            Self::En => "Number",
        }
    }

    pub fn read(&self) -> &'static str {
        match self {
            Self::Fr => "Lire",
            Self::En => "Read",
        }
    }

    pub fn smtp_password_keep_hint(&self) -> &'static str {
        match self {
            Self::Fr => "Laisser vide pour conserver le mot de passe enregistré",
            Self::En => "Leave blank to keep the saved password",
        }
    }

    pub fn login_form_incomplete(&self) -> &'static str {
        match self {
            Self::Fr => "Renseignez le nom d'utilisateur et le mot de passe.",
            Self::En => "Enter both the username and the password.",
        }
    }

    pub fn login_invalid_credentials(&self) -> &'static str {
        match self {
            Self::Fr => "Nom d'utilisateur ou mot de passe invalide.",
            Self::En => "Invalid username or password.",
        }
    }

    pub fn login_busy(&self) -> &'static str {
        match self {
            Self::Fr => "Le serveur est très sollicité. Réessayez dans quelques secondes.",
            Self::En => "The server is busy. Try again in a few seconds.",
        }
    }

    pub fn login_too_many_attempts(&self, retry_after_minutes: u64) -> String {
        match self {
            Self::Fr => {
                format!("Trop de tentatives échouées. Réessayez dans {retry_after_minutes} min.")
            }
            Self::En => {
                format!("Too many failed attempts. Try again in {retry_after_minutes} min.")
            }
        }
    }

    pub fn pdf_open_original(&self) -> &'static str {
        match self {
            Self::Fr => "Ouvrir le PDF original",
            Self::En => "Open the original PDF",
        }
    }

    pub fn pdf_page_alt(&self, page: usize, total: usize) -> String {
        match self {
            Self::Fr => format!("Page {page} sur {total}"),
            Self::En => format!("Page {page} of {total}"),
        }
    }

    pub fn download(&self) -> &'static str {
        match self {
            Self::Fr => "Télécharger",
            Self::En => "Download",
        }
    }

    pub fn send_to_device(&self) -> &'static str {
        match self {
            Self::Fr => "Liseuse",
            Self::En => "E-Reader",
        }
    }

    pub fn edit(&self) -> &'static str {
        match self {
            Self::Fr => "Éditer",
            Self::En => "Edit",
        }
    }

    pub fn save(&self) -> &'static str {
        match self {
            Self::Fr => "Enregistrer",
            Self::En => "Save",
        }
    }

    pub fn close(&self) -> &'static str {
        match self {
            Self::Fr => "Fermer",
            Self::En => "Close",
        }
    }

    pub fn delete(&self) -> &'static str {
        match self {
            Self::Fr => "Supprimer",
            Self::En => "Delete",
        }
    }

    pub fn empty_library_title(&self) -> &'static str {
        match self {
            Self::Fr => "Votre bibliothèque est vide",
            Self::En => "Your library is empty",
        }
    }

    pub fn empty_library_desc(&self) -> &'static str {
        match self {
            Self::Fr => "Téléversez votre premier ebook (EPUB ou PDF) ci-dessus pour démarrer.",
            Self::En => "Upload your first ebook (EPUB or PDF) above to get started.",
        }
    }

    pub fn page_out_of_range_title(&self) -> &'static str {
        match self {
            Self::Fr => "Aucun livre sur cette page",
            Self::En => "No books on this page",
        }
    }

    pub fn page_out_of_range_desc(&self, page: u32, page_count: u32) -> String {
        match self {
            Self::Fr => {
                format!("La page {page} n'existe pas : le catalogue compte {page_count} page(s).")
            }
            Self::En => {
                format!("Page {page} does not exist: the catalog has {page_count} page(s).")
            }
        }
    }

    pub fn skip_to_pager(&self) -> &'static str {
        match self {
            Self::Fr => "Aller à la pagination",
            Self::En => "Skip to pagination",
        }
    }

    pub fn page_out_of_range_back(&self) -> &'static str {
        match self {
            Self::Fr => "← Aller à la dernière page",
            Self::En => "← Go to the last page",
        }
    }

    pub fn empty_search_title(&self) -> &'static str {
        match self {
            Self::Fr => "Aucun résultat trouvé",
            Self::En => "No results found",
        }
    }

    pub fn empty_search_desc_prefix(&self) -> &'static str {
        match self {
            Self::Fr => "Aucun ebook ne correspond à votre recherche « ",
            Self::En => "No ebooks match your search '",
        }
    }

    pub fn empty_search_desc_suffix(&self) -> &'static str {
        match self {
            Self::Fr => " ».",
            Self::En => "'.",
        }
    }

    pub fn reset_search(&self) -> &'static str {
        match self {
            Self::Fr => "Réinitialiser la recherche",
            Self::En => "Reset search",
        }
    }

    pub fn tab_devices(&self) -> &'static str {
        match self {
            Self::Fr => "Mes Liseuses",
            Self::En => "My E-Readers",
        }
    }

    pub fn tab_smtp(&self) -> &'static str {
        match self {
            Self::Fr => "Configuration Email / SMTP",
            Self::En => "Email / SMTP Settings",
        }
    }

    pub fn tab_plugins(&self) -> &'static str {
        match self {
            Self::Fr => "Plugins",
            Self::En => "Plugins",
        }
    }

    pub fn tab_import(&self) -> &'static str {
        match self {
            Self::Fr => "Importer Calibre",
            Self::En => "Import Calibre",
        }
    }

    pub fn devices_title(&self) -> &'static str {
        match self {
            Self::Fr => "Mes Liseuses",
            Self::En => "My E-Readers",
        }
    }

    pub fn devices_desc(&self) -> &'static str {
        match self {
            Self::Fr => "Enregistrez vos liseuses pour l'envoi en un clic.",
            Self::En => "Save your e-readers for one-click dispatch.",
        }
    }

    pub fn device_name(&self) -> &'static str {
        match self {
            Self::Fr => "Nom de l'appareil",
            Self::En => "Device name",
        }
    }

    pub fn device_email(&self) -> &'static str {
        match self {
            Self::Fr => "Adresse e-mail de réception",
            Self::En => "Delivery email address",
        }
    }

    pub fn device_type(&self) -> &'static str {
        match self {
            Self::Fr => "Type de liseuse",
            Self::En => "Device type",
        }
    }

    pub fn add_device_btn(&self) -> &'static str {
        match self {
            Self::Fr => "Ajouter la liseuse",
            Self::En => "Add e-reader",
        }
    }

    pub fn empty_devices_title(&self) -> &'static str {
        match self {
            Self::Fr => "Aucune liseuse configurée",
            Self::En => "No e-readers configured",
        }
    }

    pub fn empty_devices_desc(&self) -> &'static str {
        match self {
            Self::Fr => "Ajoutez une liseuse pour envoyer vos livres directement.",
            Self::En => "Add an e-reader to send books directly.",
        }
    }

    pub fn smtp_title(&self) -> &'static str {
        match self {
            Self::Fr => "Paramètres du Serveur SMTP",
            Self::En => "SMTP Server Settings",
        }
    }

    pub fn smtp_quick_help(&self) -> &'static str {
        match self {
            Self::Fr => "Aide rapide : Gmail & Amazon Kindle",
            Self::En => "Quick guide: Gmail & Amazon Kindle",
        }
    }

    pub fn smtp_gmail_tip(&self) -> &'static str {
        match self {
            Self::Fr => "Gmail requiert un Mot de passe d'application (16 lettres) :",
            Self::En => "Gmail requires a 16-character App Password:",
        }
    }

    pub fn smtp_amazon_tip(&self) -> &'static str {
        match self {
            Self::Fr => "Kindle : autorisez votre adresse d'expédition dans vos paramètres Amazon (Documents personnels).",
            Self::En => "Kindle: whitelist your sender email in Amazon Personal Document Settings.",
        }
    }

    pub fn smtp_host(&self) -> &'static str {
        match self {
            Self::Fr => "Serveur SMTP (Hôte) *",
            Self::En => "SMTP Server (Host) *",
        }
    }

    pub fn smtp_port(&self) -> &'static str {
        match self {
            Self::Fr => "Port SMTP *",
            Self::En => "SMTP Port *",
        }
    }

    pub fn smtp_encryption(&self) -> &'static str {
        match self {
            Self::Fr => "Sécurité / Chiffrement *",
            Self::En => "Security / Encryption *",
        }
    }

    pub fn smtp_encryption_none(&self) -> &'static str {
        match self {
            Self::Fr => "Aucun",
            Self::En => "None",
        }
    }

    pub fn smtp_address_example(&self) -> &'static str {
        match self {
            Self::Fr => "votre.adresse@gmail.com",
            Self::En => "your.address@gmail.com",
        }
    }

    pub fn smtp_username(&self) -> &'static str {
        match self {
            Self::Fr => "Nom d'utilisateur / Email *",
            Self::En => "Username / Email *",
        }
    }

    pub fn smtp_password(&self) -> &'static str {
        match self {
            Self::Fr => "Mot de passe SMTP *",
            Self::En => "SMTP Password *",
        }
    }

    pub fn smtp_sender_email(&self) -> &'static str {
        match self {
            Self::Fr => "Email expéditeur *",
            Self::En => "Sender email *",
        }
    }

    pub fn smtp_sender_name(&self) -> &'static str {
        match self {
            Self::Fr => "Nom affiché de l'expéditeur",
            Self::En => "Sender display name",
        }
    }

    pub fn smtp_save_btn(&self) -> &'static str {
        match self {
            Self::Fr => "Enregistrer la configuration",
            Self::En => "Save configuration",
        }
    }

    pub fn smtp_test_title(&self) -> &'static str {
        match self {
            Self::Fr => "Tester la connexion SMTP",
            Self::En => "Test SMTP connection",
        }
    }

    pub fn smtp_test_recipient(&self) -> &'static str {
        match self {
            Self::Fr => "Email destinataire pour le test",
            Self::En => "Test recipient email",
        }
    }

    pub fn smtp_test_btn(&self) -> &'static str {
        match self {
            Self::Fr => "Tester la connexion",
            Self::En => "Test connection",
        }
    }

    pub fn smtp_saved_alert(&self) -> &'static str {
        match self {
            Self::Fr => "Configuration SMTP enregistrée avec succès !",
            Self::En => "SMTP configuration saved successfully!",
        }
    }

    pub fn picker_title(&self) -> &'static str {
        match self {
            Self::Fr => "Envoyer vers une liseuse",
            Self::En => "Send to E-Reader",
        }
    }

    pub fn picker_custom(&self) -> &'static str {
        match self {
            Self::Fr => "Autre adresse e-mail...",
            Self::En => "Other email address...",
        }
    }

    pub fn picker_manage(&self) -> &'static str {
        match self {
            Self::Fr => "Gérer les liseuses",
            Self::En => "Manage e-readers",
        }
    }

    pub fn picker_send_btn(&self) -> &'static str {
        match self {
            Self::Fr => "Envoyer vers la liseuse",
            Self::En => "Send to e-reader",
        }
    }

    pub fn picker_sending(&self) -> &'static str {
        match self {
            Self::Fr => "Envoi en cours...",
            Self::En => "Sending...",
        }
    }

    pub fn picker_sent(&self) -> &'static str {
        match self {
            Self::Fr => "Envoyé avec succès !",
            Self::En => "Sent successfully!",
        }
    }

    pub fn reader_back(&self) -> &'static str {
        match self {
            Self::Fr => "Bibliothèque",
            Self::En => "Library",
        }
    }

    pub fn nav_ereader(&self) -> &'static str {
        match self {
            Self::Fr => "Liseuse",
            Self::En => "E-reader",
        }
    }

    pub fn brand_home_aria(&self) -> &'static str {
        match self {
            Self::Fr => "Accueil Foxing",
            Self::En => "Foxing Home",
        }
    }

    pub fn main_navigation_aria(&self) -> &'static str {
        match self {
            Self::Fr => "Navigation principale",
            Self::En => "Main navigation",
        }
    }

    pub fn ereader_kindle(&self) -> &'static str {
        match self {
            Self::Fr => "Liseuse / Kindle",
            Self::En => "E-reader / Kindle",
        }
    }

    pub fn filter_format(&self) -> &'static str {
        match self {
            Self::Fr => "Format",
            Self::En => "Format",
        }
    }

    pub fn sort_by(&self) -> &'static str {
        match self {
            Self::Fr => "Trier par",
            Self::En => "Sort by",
        }
    }

    pub fn filter_format_label(&self) -> &'static str {
        match self {
            Self::Fr => "Format :",
            Self::En => "Format:",
        }
    }

    pub fn shelf_label(&self) -> &'static str {
        match self {
            Self::Fr => "Étagère :",
            Self::En => "Shelf:",
        }
    }

    pub fn shelf_choice(&self) -> &'static str {
        match self {
            Self::Fr => "Choisir une étagère",
            Self::En => "Choose a shelf",
        }
    }

    pub fn all_shelves(&self) -> &'static str {
        match self {
            Self::Fr => "Toutes les étagères",
            Self::En => "All shelves",
        }
    }

    pub fn shelf_group(&self, shared: bool) -> &'static str {
        match (self, shared) {
            (Self::Fr, true) => "Partagées",
            (Self::En, true) => "Shared",
            (Self::Fr, false) => "Mes étagères",
            (Self::En, false) => "My shelves",
        }
    }

    pub fn sort_by_label(&self) -> &'static str {
        match self {
            Self::Fr => "Trier par :",
            Self::En => "Sort by:",
        }
    }

    pub fn footer_opds_catalog(&self) -> &'static str {
        match self {
            Self::Fr => "Catalogue OPDS",
            Self::En => "OPDS catalog",
        }
    }

    pub fn plugins_upload_title(&self) -> &'static str {
        match self {
            Self::Fr => "Installer un plugin",
            Self::En => "Install a plugin",
        }
    }

    pub fn plugins_upload_disabled(&self) -> &'static str {
        match self {
            Self::Fr => "Le téléversement de plugins est désactivé sur ce serveur. Définissez ALLOW_PLUGIN_UPLOAD=true pour l'activer.",
            Self::En => "Plugin upload is disabled on this server. Set ALLOW_PLUGIN_UPLOAD=true to enable it.",
        }
    }

    pub fn plugins_upload_desc(&self) -> &'static str {
        match self {
            Self::Fr => "Téléversez une archive .zip contenant un fichier plugin.json valide.",
            Self::En => "Upload a .zip archive containing a valid plugin.json file.",
        }
    }

    pub fn plugins_upload_btn(&self) -> &'static str {
        match self {
            Self::Fr => "Installer",
            Self::En => "Install",
        }
    }

    pub fn plugins_delete_btn(&self) -> &'static str {
        match self {
            Self::Fr => "Supprimer",
            Self::En => "Delete",
        }
    }

    pub fn plugins_delete_confirm(&self) -> &'static str {
        match self {
            Self::Fr => "Voulez-vous vraiment supprimer ce plugin définitivement ?",
            Self::En => "Are you sure you want to permanently delete this plugin?",
        }
    }

    pub fn plugins_success_installed(&self) -> &'static str {
        match self {
            Self::Fr => "Plugin installé avec succès !",
            Self::En => "Plugin installed successfully!",
        }
    }

    pub fn plugins_success_deleted(&self) -> &'static str {
        match self {
            Self::Fr => "Plugin supprimé avec succès !",
            Self::En => "Plugin deleted successfully!",
        }
    }

    pub fn plugins_empty_notice(&self) -> &'static str {
        match self {
            Self::Fr => "Aucun plugin configuré ou installé.",
            Self::En => "No plugins configured or installed.",
        }
    }

    pub fn import_title(&self) -> &'static str {
        match self {
            Self::Fr => "Importer une Bibliothèque Foxing",
            Self::En => "Import a Foxing Library",
        }
    }

    pub fn import_desc(&self) -> &'static str {
        match self {
            Self::Fr => "Importez vos livres, auteurs, résumés et fichiers depuis une instance Calibre locale ou une archive.",
            Self::En => "Import your books, authors, summaries, and files from a local Calibre instance or an archive.",
        }
    }

    pub fn import_tab_path(&self) -> &'static str {
        match self {
            Self::Fr => "Dossier Serveur",
            Self::En => "Server Directory",
        }
    }

    pub fn import_tab_upload(&self) -> &'static str {
        match self {
            Self::Fr => "Fichier / Archive",
            Self::En => "File / Archive",
        }
    }

    pub fn import_path_label(&self) -> &'static str {
        match self {
            Self::Fr => "Chemin absolu vers la bibliothèque Calibre :",
            Self::En => "Absolute path to the Calibre library:",
        }
    }

    pub fn import_path_placeholder(&self) -> &'static str {
        match self {
            Self::Fr => "/chemin/vers/bibliotheque/calibre",
            Self::En => "/path/to/calibre/library",
        }
    }

    pub fn import_path_help(&self) -> &'static str {
        match self {
            Self::Fr => "Le dossier doit contenir metadata.db et les dossiers des livres.",
            Self::En => "The directory must contain metadata.db and the book folders.",
        }
    }

    pub fn import_btn_path(&self) -> &'static str {
        match self {
            Self::Fr => "Lancer l'importation depuis le dossier",
            Self::En => "Start Import from Directory",
        }
    }

    pub fn import_file_label(&self) -> &'static str {
        match self {
            Self::Fr => "Fichier metadata.db ou archive .zip de la bibliothèque :",
            Self::En => "metadata.db file or .zip archive of the library:",
        }
    }

    pub fn import_btn_file(&self) -> &'static str {
        match self {
            Self::Fr => "Téléverser et importer",
            Self::En => "Upload and Import",
        }
    }

    pub fn import_results_title(&self) -> &'static str {
        match self {
            Self::Fr => "Rapport d'importation",
            Self::En => "Import Report",
        }
    }

    pub fn import_stat_books(&self) -> &'static str {
        match self {
            Self::Fr => "Livres importés",
            Self::En => "Books imported",
        }
    }

    pub fn import_stat_updated(&self) -> &'static str {
        match self {
            Self::Fr => "Livres mis à jour",
            Self::En => "Books updated",
        }
    }

    pub fn import_stat_authors(&self) -> &'static str {
        match self {
            Self::Fr => "Auteurs importés",
            Self::En => "Authors imported",
        }
    }

    pub fn import_stat_files(&self) -> &'static str {
        match self {
            Self::Fr => "Fichiers importés",
            Self::En => "Files imported",
        }
    }

    pub fn import_stat_skipped(&self) -> &'static str {
        match self {
            Self::Fr => "Livres ignorés (doublons)",
            Self::En => "Books skipped (duplicates)",
        }
    }

    pub fn import_stat_errors(&self) -> &'static str {
        match self {
            Self::Fr => "Avertissements / Erreurs",
            Self::En => "Warnings / Errors",
        }
    }

    pub fn import_status_working(&self) -> &'static str {
        match self {
            Self::Fr => "Importation en cours, veuillez patienter...",
            Self::En => "Import in progress, please wait...",
        }
    }

    pub fn import_status_success(&self) -> &'static str {
        match self {
            Self::Fr => "Importation terminée avec succès !",
            Self::En => "Import completed successfully!",
        }
    }

    pub fn import_status_error(&self) -> &'static str {
        match self {
            Self::Fr => "Échec de l'importation.",
            Self::En => "Import failed.",
        }
    }

    pub fn import_no_errors(&self) -> &'static str {
        match self {
            Self::Fr => "Aucun avertissement ou erreur.",
            Self::En => "No warnings or errors.",
        }
    }
    pub fn opds_portal_page_title(&self) -> &'static str {
        match self {
            Self::Fr => "Synchronisation Liseuse & OPDS — Foxing",
            Self::En => "E-Reader & OPDS Sync — Foxing",
        }
    }

    pub fn opds_kindle_guide_title(&self) -> &'static str {
        match self {
            Self::Fr => "Guide Amazon Kindle",
            Self::En => "Amazon Kindle Guide",
        }
    }

    pub fn opds_kindle_guide_intro(&self) -> &'static str {
        match self {
            Self::Fr => "Pour transférer vos ebooks sur votre liseuse Kindle, vous disposez de deux méthodes simples et rapides :",
            Self::En => "To transfer your ebooks to your Kindle e-reader, you have two quick and simple methods:",
        }
    }

    pub fn opds_method_browser_title(&self) -> &'static str {
        match self {
            Self::Fr => {
                "Méthode 1 : Téléchargement direct depuis le navigateur du Kindle (Recommandé)"
            }
            Self::En => "Method 1: Direct download from the Kindle web browser (Recommended)",
        }
    }

    pub fn opds_step_open_browser_prefix(&self) -> &'static str {
        match self {
            Self::Fr => "Sur votre Kindle, ouvrez le menu (⋮) et appuyez sur ",
            Self::En => "On your Kindle, open the menu (⋮) and tap ",
        }
    }

    pub fn opds_step_open_browser_emphasis(&self) -> &'static str {
        match self {
            Self::Fr => "Navigateur Web",
            Self::En => "Web Browser",
        }
    }

    pub fn opds_step_open_browser_suffix(&self) -> &'static str {
        match self {
            Self::Fr => " (ou Navigateur expérimental).",
            Self::En => " (or Experimental Browser).",
        }
    }

    pub fn opds_step_type_address(&self) -> &'static str {
        match self {
            Self::Fr => "Dans le navigateur du Kindle, tapez cette adresse : ",
            Self::En => "In the Kindle browser, type this address: ",
        }
    }

    pub fn opds_step_download_prefix(&self) -> &'static str {
        match self {
            Self::Fr => "Appuyez sur le bouton ",
            Self::En => "Tap the ",
        }
    }

    pub fn opds_step_download_suffix(&self) -> &'static str {
        match self {
            Self::Fr => " en face de votre livre dans la liste ci-dessous. Le livre s'ajoute directement à votre bibliothèque Kindle !",
            Self::En => " button next to your book in the list below. The book is added straight to your Kindle library!",
        }
    }

    pub fn opds_method_email_title(&self) -> &'static str {
        match self {
            Self::Fr => "Méthode 2 : Envoi sans fil par email (Send-to-Kindle)",
            Self::En => "Method 2: Wireless delivery by email (Send-to-Kindle)",
        }
    }

    pub fn opds_method_email_prefix(&self) -> &'static str {
        match self {
            Self::Fr => "Sur la page d'accueil de la bibliothèque, cliquez sur la fiche du livre souhaité puis sur le bouton ",
            Self::En => "On the library home page, open the card of the book you want, then tap the ",
        }
    }

    pub fn opds_method_email_middle(&self) -> &'static str {
        match self {
            Self::Fr => ". Entrez votre adresse Kindle (",
            Self::En => ". Enter your Kindle address (",
        }
    }

    pub fn kindle_address_example(&self) -> &'static str {
        match self {
            Self::Fr => "votre_nom@kindle.com",
            Self::En => "your_name@kindle.com",
        }
    }

    pub fn opds_method_email_suffix(&self) -> &'static str {
        match self {
            Self::Fr => ") pour recevoir le livre sans fil !",
            Self::En => ") to receive the book wirelessly!",
        }
    }

    pub fn opds_feed_title(&self) -> &'static str {
        match self {
            Self::Fr => "Flux OPDS pour Applications Mobiles",
            Self::En => "OPDS Feed for Mobile Apps",
        }
    }

    pub fn opds_feed_intro(&self) -> &'static str {
        match self {
            Self::Fr => "Pour synchroniser vos liseuses Kobo ou vos applications (Moon+ Reader, FBReader, KOReader, Thorium), collez cette adresse dans l'onglet Catalogues OPDS :",
            Self::En => "To sync your Kobo e-readers or your apps (Moon+ Reader, FBReader, KOReader, Thorium), paste this address into the OPDS Catalogs tab:",
        }
    }

    pub fn opds_feed_url_aria(&self) -> &'static str {
        match self {
            Self::Fr => "URL du flux OPDS",
            Self::En => "OPDS feed URL",
        }
    }

    pub fn opds_copy_feed_url(&self) -> &'static str {
        match self {
            Self::Fr => "Copier l'URL OPDS",
            Self::En => "Copy OPDS URL",
        }
    }

    pub fn opds_raw_feed_hint(&self) -> &'static str {
        match self {
            Self::Fr => "Afficher le flux XML brut",
            Self::En => "Show the raw XML feed",
        }
    }

    pub fn opds_raw_feed(&self) -> &'static str {
        match self {
            Self::Fr => "Flux XML brut",
            Self::En => "Raw XML feed",
        }
    }

    pub fn opds_feed_url_copied(&self) -> &'static str {
        match self {
            Self::Fr => "URL copiée dans le presse-papier !",
            Self::En => "URL copied to the clipboard!",
        }
    }

    pub fn opds_available_books_title(&self) -> &'static str {
        match self {
            Self::Fr => "Livres Disponibles (Téléchargement Direct)",
            Self::En => "Available Books (Direct Download)",
        }
    }

    pub fn opds_available_books_intro(&self) -> &'static str {
        match self {
            Self::Fr => "Téléchargez directement vos livres au format EPUB ou PDF :",
            Self::En => "Download your books directly in EPUB or PDF format:",
        }
    }

    pub fn device_already_registered(&self) -> &'static str {
        match self {
            Self::Fr => "Cette adresse de liseuse est déjà enregistrée : rien n'a été ajouté.",
            Self::En => "This e-reader address is already registered: nothing was added.",
        }
    }

    pub fn devices_page_title(&self) -> &'static str {
        match self {
            Self::Fr => "Gestion des Liseuses",
            Self::En => "Device management",
        }
    }

    pub fn opds_feed_labels(&self) -> application::OpdsFeedLabels {
        match self {
            Self::Fr => application::OpdsFeedLabels {
                catalog_title: "Bibliothèque Foxing",
                all_books: "Tous les livres",
                all_books_summary: "Parcourir tous les livres du catalogue",
                recent: "Récemment ajoutés",
                recent_summary: "Les derniers livres ajoutés à la bibliothèque",
                search: "Recherche dans le catalogue",
                search_results_prefix: "Recherche : ",
                home: "Accueil",
                shelves: "Étagères",
                shelves_summary: "Les étagères partagées et les vôtres",
                book_count_prefix: "Livres : ",
                authors: "Auteurs",
                authors_summary: "Parcourir les auteurs et leurs livres",
                series: "Séries",
                series_summary: "Parcourir les séries, dans l'ordre de lecture",
            },
            Self::En => application::OpdsFeedLabels {
                catalog_title: "Foxing Library",
                all_books: "All books",
                all_books_summary: "Browse every book in the catalog",
                recent: "Recently added",
                recent_summary: "The latest books added to the library",
                search: "Search the catalog",
                search_results_prefix: "Search: ",
                home: "Home",
                shelves: "Shelves",
                shelves_summary: "Shared shelves and your own",
                book_count_prefix: "Books: ",
                authors: "Authors",
                authors_summary: "Browse authors and their books",
                series: "Series",
                series_summary: "Browse series in reading order",
            },
        }
    }

    pub fn format_only_aria(&self, format: &str) -> String {
        match self {
            Self::Fr => format!("Format {format} uniquement"),
            Self::En => format!("{format} format only"),
        }
    }

    pub fn smtp_test_sent(&self, recipient: &str) -> String {
        match self {
            Self::Fr => format!("E-mail de test envoyé avec succès vers '{recipient}' !"),
            Self::En => format!("Test email sent to '{recipient}'."),
        }
    }

    pub fn download_book_in_format(&self, title: &str, format: &str) -> String {
        match self {
            Self::Fr => format!("Télécharger {title} au format {format}"),
            Self::En => format!("Download {title} in {format} format"),
        }
    }

    pub fn error_page_heading(
        &self,
        problem: crate::components::error_page::PageProblem,
    ) -> &'static str {
        use crate::components::error_page::PageProblem;
        match (self, problem) {
            (Self::Fr, PageProblem::InvalidAddress) => "Adresse non valide",
            (Self::En, PageProblem::InvalidAddress) => "This address is not valid",
            (Self::Fr, PageProblem::Forbidden) => "Accès refusé",
            (Self::En, PageProblem::Forbidden) => "Access denied",
            (Self::Fr, PageProblem::NotFound) => "Page introuvable",
            (Self::En, PageProblem::NotFound) => "Page not found",
            (Self::Fr, PageProblem::TooLarge) => "Livre trop volumineux",
            (Self::En, PageProblem::TooLarge) => "This book is too large to open",
            (Self::Fr, PageProblem::Unreadable) => "Ce livre ne peut pas être ouvert",
            (Self::En, PageProblem::Unreadable) => "This book cannot be opened",
            (Self::Fr, PageProblem::Busy) => "Serveur occupé",
            (Self::En, PageProblem::Busy) => "The server is busy",
            (Self::Fr, PageProblem::ServerFault) => "Une erreur est survenue",
            (Self::En, PageProblem::ServerFault) => "Something went wrong",
        }
    }

    pub fn error_page_detail(
        &self,
        problem: crate::components::error_page::PageProblem,
    ) -> &'static str {
        use crate::components::error_page::PageProblem;
        match (self, problem) {
            (Self::Fr, PageProblem::InvalidAddress) => "Le lien ou une valeur de l’adresse est incorrect. Vérifiez-le ou revenez à la bibliothèque.",
            (Self::En, PageProblem::InvalidAddress) => "The link or a value in the address is not right. Check it or go back to the library.",
            (Self::Fr, PageProblem::Forbidden) => "Votre compte ne permet pas d’ouvrir cette page.",
            (Self::En, PageProblem::Forbidden) => "Your account cannot open this page.",
            (Self::Fr, PageProblem::NotFound) => "Cette page ou ce livre n’existe pas, ou son fichier n’est plus dans la bibliothèque.",
            (Self::En, PageProblem::NotFound) => "This page or book does not exist, or its file is no longer in the library.",
            (Self::Fr, PageProblem::TooLarge) => "Ce livre dépasse la taille que le lecteur peut ouvrir. Vous pouvez toujours le télécharger.",
            (Self::En, PageProblem::TooLarge) => "This book is larger than the reader can open. You can still download it.",
            (Self::Fr, PageProblem::Unreadable) => "Son fichier est endommagé ou dans un format que le lecteur ne prend pas en charge.",
            (Self::En, PageProblem::Unreadable) => "Its file is damaged or in a format the reader does not support.",
            (Self::Fr, PageProblem::Busy) => "Trop de demandes en ce moment. Patientez un instant puis réessayez.",
            (Self::En, PageProblem::Busy) => "Too many requests right now. Wait a moment, then try again.",
            (Self::Fr, PageProblem::ServerFault) => "Le serveur n’a pas pu afficher cette page. Réessayez plus tard.",
            (Self::En, PageProblem::ServerFault) => "The server could not show this page. Try again later.",
        }
    }

    pub fn error_page_status(&self, code: u16) -> String {
        match self {
            Self::Fr => format!("Erreur {code}"),
            Self::En => format!("Error {code}"),
        }
    }

    pub fn error_page_home(&self) -> &'static str {
        match self {
            Self::Fr => "Retour à la bibliothèque",
            Self::En => "Back to the library",
        }
    }
}

#[axum::async_trait]
impl<S> FromRequestParts<S> for Language
where
    S: Send + Sync,
{
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        if let Some(query) = parts.uri.query() {
            for pair in query.split('&') {
                if let Some(val) = pair.strip_prefix("lang=") {
                    if let Some(lang) = Language::from_code(val) {
                        return Ok(lang);
                    }
                }
            }
        }

        if let Some(cookie_header) = parts.headers.get(COOKIE).and_then(|h| h.to_str().ok()) {
            for cookie in cookie_header.split(';') {
                let cookie = cookie.trim();
                if let Some(val) = cookie.strip_prefix("foxing_lang=") {
                    if let Some(lang) = Language::from_code(val) {
                        return Ok(lang);
                    }
                }
            }
        }

        if let Some(accept) = parts
            .headers
            .get(ACCEPT_LANGUAGE)
            .and_then(|h| h.to_str().ok())
        {
            let lower = accept.to_ascii_lowercase();
            if lower.starts_with("en") {
                return Ok(Self::En);
            }
            if lower.starts_with("fr") {
                return Ok(Self::Fr);
            }
        }

        Ok(Self::Fr)
    }
}

impl Language {
    pub fn tab_users(&self) -> &'static str {
        match self {
            Self::Fr => "Utilisateurs",
            Self::En => "Users",
        }
    }

    pub fn users_page_title(&self) -> &'static str {
        match self {
            Self::Fr => "Gestion des utilisateurs",
            Self::En => "User management",
        }
    }

    pub fn users_list_title(&self) -> &'static str {
        match self {
            Self::Fr => "Comptes",
            Self::En => "Accounts",
        }
    }

    pub fn users_add_title(&self) -> &'static str {
        match self {
            Self::Fr => "Ajouter un utilisateur",
            Self::En => "Add a user",
        }
    }

    pub fn users_add_btn(&self) -> &'static str {
        match self {
            Self::Fr => "Créer le compte",
            Self::En => "Create account",
        }
    }

    pub fn users_add_hint(&self) -> &'static str {
        match self {
            Self::Fr => "Communiquez ce mot de passe à la personne : elle pourra le changer depuis « Mon compte ». Les mêmes identifiants servent pour OPDS.",
            Self::En => "Give this password to the person: they can change it from “My account”. The same credentials work for OPDS.",
        }
    }

    pub fn username_label(&self) -> &'static str {
        match self {
            Self::Fr => "Nom d'utilisateur",
            Self::En => "Username",
        }
    }

    pub fn password_label(&self) -> &'static str {
        match self {
            Self::Fr => "Mot de passe",
            Self::En => "Password",
        }
    }

    pub fn role_label(&self) -> &'static str {
        match self {
            Self::Fr => "Rôle",
            Self::En => "Role",
        }
    }

    pub fn role_name(&self, role: domain::UserRole) -> &'static str {
        match (self, role) {
            (Self::Fr, domain::UserRole::Admin) => "Administrateur",
            (Self::En, domain::UserRole::Admin) => "Administrator",
            (Self::Fr, domain::UserRole::Member) => "Membre",
            (Self::En, domain::UserRole::Member) => "Member",
        }
    }

    pub fn role_hint(&self) -> &'static str {
        match self {
            Self::Fr => "Un membre lit, ajoute et modifie des livres. Un administrateur gère aussi les paramètres, les suppressions et les comptes.",
            Self::En => "A member reads, adds and edits books. An administrator also manages settings, deletions and accounts.",
        }
    }

    pub fn users_you(&self) -> &'static str {
        match self {
            Self::Fr => "Vous",
            Self::En => "You",
        }
    }

    pub fn users_created_on(&self) -> &'static str {
        match self {
            Self::Fr => "Créé le ",
            Self::En => "Created on ",
        }
    }

    pub fn users_change_role_btn(&self) -> &'static str {
        match self {
            Self::Fr => "Changer le rôle",
            Self::En => "Change role",
        }
    }

    pub fn users_new_password_label(&self, username: &str) -> String {
        match self {
            Self::Fr => format!("Nouveau mot de passe pour {username}"),
            Self::En => format!("New password for {username}"),
        }
    }

    pub fn users_reset_password_btn(&self) -> &'static str {
        match self {
            Self::Fr => "Réinitialiser",
            Self::En => "Reset",
        }
    }

    pub fn users_delete_confirm(&self, username: &str) -> String {
        match self {
            Self::Fr => format!("Supprimer le compte {username} ? Ses sessions seront fermées. Les livres de la bibliothèque sont conservés."),
            Self::En => format!("Delete the account {username}? Its sessions will be closed. The library's books are kept."),
        }
    }

    pub fn users_own_account_link(&self) -> &'static str {
        match self {
            Self::Fr => "Gérer mon compte",
            Self::En => "Manage my account",
        }
    }

    pub fn users_notice(&self, status: &str) -> Option<&'static str> {
        Some(match (self, status) {
            (Self::Fr, "created") => "Compte créé.",
            (Self::En, "created") => "Account created.",
            (Self::Fr, "role") => "Rôle mis à jour.",
            (Self::En, "role") => "Role updated.",
            (Self::Fr, "password") => {
                "Mot de passe réinitialisé : les sessions de ce compte ont été fermées."
            }
            (Self::En, "password") => "Password reset: this account's sessions were closed.",
            (Self::Fr, "deleted") => "Compte supprimé.",
            (Self::En, "deleted") => "Account deleted.",
            _ => return None,
        })
    }

    pub fn users_username_taken(&self) -> &'static str {
        match self {
            Self::Fr => "Ce nom d'utilisateur est déjà pris : aucun compte n'a été créé.",
            Self::En => "This username is already taken: no account was created.",
        }
    }

    pub fn users_username_rules(&self) -> &'static str {
        match self {
            Self::Fr => "Le nom d'utilisateur doit faire de 3 à 50 caractères : lettres, chiffres, « _ » ou « - ».",
            Self::En => "The username must be 3 to 50 characters: letters, digits, “_” or “-”.",
        }
    }

    pub fn password_rules(&self) -> &'static str {
        match self {
            Self::Fr => "Le mot de passe doit faire de 6 à 128 caractères.",
            Self::En => "The password must be 6 to 128 characters.",
        }
    }

    pub fn users_last_admin(&self) -> &'static str {
        match self {
            Self::Fr => "Il doit rester au moins un administrateur : rien n'a été modifié.",
            Self::En => "At least one administrator must remain: nothing was changed.",
        }
    }

    pub fn users_gone(&self) -> &'static str {
        match self {
            Self::Fr => "Ce compte n'existe plus.",
            Self::En => "This account no longer exists.",
        }
    }

    pub fn users_own_account_refused(&self) -> &'static str {
        match self {
            Self::Fr => "Modifiez votre propre compte depuis la page « Mon compte ».",
            Self::En => "Change your own account from the “My account” page.",
        }
    }

    pub fn account_page_title(&self) -> &'static str {
        match self {
            Self::Fr => "Mon compte",
            Self::En => "My account",
        }
    }

    pub fn account_opds_note(&self) -> &'static str {
        match self {
            Self::Fr => "Pour une liseuse OPDS, créez plutôt un mot de passe d'application ci-dessous : il ne donne accès qu'à la lecture et se révoque sans toucher à votre mot de passe.",
            Self::En => "For an OPDS e-reader, create an app password below instead: it only grants reading and can be revoked without touching your password.",
        }
    }

    pub fn app_passwords_title(&self) -> &'static str {
        match self {
            Self::Fr => "Mots de passe d'application (OPDS)",
            Self::En => "App passwords (OPDS)",
        }
    }

    pub fn app_passwords_intro(&self) -> &'static str {
        match self {
            Self::Fr => "Un mot de passe par liseuse ou application (KOReader, Moon+ Reader, Panels…). Il sert uniquement à parcourir le catalogue et télécharger des livres : il ne permet ni de se connecter au site, ni de modifier quoi que ce soit.",
            Self::En => "One password per e-reader or app (KOReader, Moon+ Reader, Panels…). It only browses the catalog and downloads books: it cannot sign in to the site or change anything.",
        }
    }

    pub fn app_passwords_empty(&self) -> &'static str {
        match self {
            Self::Fr => "Aucun mot de passe d'application pour l'instant.",
            Self::En => "No app passwords yet.",
        }
    }

    pub fn app_password_label(&self) -> &'static str {
        match self {
            Self::Fr => "Nom de l'appareil ou de l'application",
            Self::En => "Device or app name",
        }
    }

    pub fn app_password_label_placeholder(&self) -> &'static str {
        match self {
            Self::Fr => "KOReader du salon",
            Self::En => "Living room KOReader",
        }
    }

    pub fn app_password_create_btn(&self) -> &'static str {
        match self {
            Self::Fr => "Créer",
            Self::En => "Create",
        }
    }

    pub fn app_password_issued(&self, label: &str) -> String {
        match self {
            Self::Fr => format!("Mot de passe créé pour « {label} ». Copiez-le maintenant : il ne sera plus affiché."),
            Self::En => format!("Password created for “{label}”. Copy it now: it will not be shown again."),
        }
    }

    pub fn app_password_issued_hint(&self, username: &str) -> String {
        match self {
            Self::Fr => format!("Dans l'application, saisissez l'utilisateur « {username} » et ce mot de passe (avec ou sans les tirets)."),
            Self::En => format!("In the app, enter the username “{username}” and this password (with or without the dashes)."),
        }
    }

    pub fn app_password_last_used(&self) -> &'static str {
        match self {
            Self::Fr => "Dernière utilisation le ",
            Self::En => "Last used on ",
        }
    }

    pub fn app_password_never_used(&self) -> &'static str {
        match self {
            Self::Fr => "Jamais utilisé",
            Self::En => "Never used",
        }
    }

    pub fn app_password_revoke(&self) -> &'static str {
        match self {
            Self::Fr => "Révoquer",
            Self::En => "Revoke",
        }
    }

    pub fn app_password_revoke_confirm(&self, label: &str) -> String {
        match self {
            Self::Fr => {
                format!("Révoquer « {label} » ? L'appareil n'aura plus accès au catalogue.")
            }
            Self::En => format!("Revoke “{label}”? The device will lose access to the catalog."),
        }
    }

    pub fn app_password_revoked(&self) -> &'static str {
        match self {
            Self::Fr => "Mot de passe d'application révoqué.",
            Self::En => "App password revoked.",
        }
    }

    pub fn app_password_label_rules(&self) -> &'static str {
        match self {
            Self::Fr => "Donnez un nom de 1 à 50 caractères.",
            Self::En => "Use a name of 1 to 50 characters.",
        }
    }

    pub fn app_password_limit_reached(&self) -> &'static str {
        match self {
            Self::Fr => "Limite atteinte : révoquez un mot de passe d'application avant d'en créer un autre.",
            Self::En => "Limit reached: revoke an app password before creating another one.",
        }
    }

    pub fn app_password_gone(&self) -> &'static str {
        match self {
            Self::Fr => "Ce mot de passe d'application n'existe plus.",
            Self::En => "This app password no longer exists.",
        }
    }

    pub fn account_change_password_title(&self) -> &'static str {
        match self {
            Self::Fr => "Changer de mot de passe",
            Self::En => "Change password",
        }
    }

    pub fn account_current_password(&self) -> &'static str {
        match self {
            Self::Fr => "Mot de passe actuel",
            Self::En => "Current password",
        }
    }

    pub fn account_new_password(&self) -> &'static str {
        match self {
            Self::Fr => "Nouveau mot de passe",
            Self::En => "New password",
        }
    }

    pub fn account_confirm_password(&self) -> &'static str {
        match self {
            Self::Fr => "Confirmez le nouveau mot de passe",
            Self::En => "Confirm the new password",
        }
    }

    pub fn account_change_password_btn(&self) -> &'static str {
        match self {
            Self::Fr => "Changer le mot de passe",
            Self::En => "Change password",
        }
    }

    pub fn account_change_password_hint(&self) -> &'static str {
        match self {
            Self::Fr => "Vos autres sessions seront fermées. Les mots de passe d'application restent valides ; une liseuse qui utilise ce mot de passe-ci devra être mise à jour.",
            Self::En => "Your other sessions will be closed. App passwords keep working; an e-reader that uses this password will need the new one.",
        }
    }

    pub fn account_password_changed(&self) -> &'static str {
        match self {
            Self::Fr => "Mot de passe changé : vos autres sessions ont été fermées.",
            Self::En => "Password changed: your other sessions were closed.",
        }
    }

    pub fn account_wrong_password(&self) -> &'static str {
        match self {
            Self::Fr => "Le mot de passe actuel est incorrect : rien n'a été modifié.",
            Self::En => "The current password is wrong: nothing was changed.",
        }
    }

    pub fn account_passwords_differ(&self) -> &'static str {
        match self {
            Self::Fr => "Les deux nouveaux mots de passe ne sont pas identiques.",
            Self::En => "The two new passwords do not match.",
        }
    }
}
