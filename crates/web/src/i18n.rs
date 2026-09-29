use axum::extract::FromRequestParts;
use axum::http::header::{ACCEPT_LANGUAGE, COOKIE};
use axum::http::request::Parts;
use serde::{Deserialize, Serialize};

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

    pub fn search_placeholder(&self) -> &'static str {
        match self {
            Self::Fr => "Rechercher un livre, auteur...",
            Self::En => "Search books, authors...",
        }
    }

    pub fn add_book(&self) -> &'static str {
        match self {
            Self::Fr => "Ajouter un livre",
            Self::En => "Add book",
        }
    }

    pub fn theme(&self) -> &'static str {
        match self {
            Self::Fr => "Thème",
            Self::En => "Theme",
        }
    }

    pub fn theme_labels(&self) -> islands::ThemeLabels {
        let (dark, light) = match self {
            Self::Fr => ("Sombre", "Clair"),
            Self::En => ("Dark", "Light"),
        };
        islands::ThemeLabels {
            title: self.theme().to_string(),
            dark: dark.to_string(),
            light: light.to_string(),
            black: "OLED".to_string(),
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

    pub fn login_invalid_credentials(&self) -> &'static str {
        match self {
            Self::Fr => "Nom d'utilisateur ou mot de passe invalide.",
            Self::En => "Invalid username or password.",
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

    pub fn optimize(&self) -> &'static str {
        match self {
            Self::Fr => "Optimiser",
            Self::En => "Optimize",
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

    pub fn cancel(&self) -> &'static str {
        match self {
            Self::Fr => "Annuler",
            Self::En => "Cancel",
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

    pub fn author_label(&self) -> &'static str {
        match self {
            Self::Fr => "Auteur : ",
            Self::En => "Author: ",
        }
    }

    pub fn added_label(&self) -> &'static str {
        match self {
            Self::Fr => "Ajouté le : ",
            Self::En => "Added: ",
        }
    }

    pub fn synopsis_label(&self) -> &'static str {
        match self {
            Self::Fr => "Résumé",
            Self::En => "Summary",
        }
    }

    pub fn synopsis_empty(&self) -> &'static str {
        match self {
            Self::Fr => "Aucun résumé disponible.",
            Self::En => "No summary available.",
        }
    }

    pub fn title_field(&self) -> &'static str {
        match self {
            Self::Fr => "Titre :",
            Self::En => "Title:",
        }
    }

    pub fn author_field(&self) -> &'static str {
        match self {
            Self::Fr => "Auteur :",
            Self::En => "Author:",
        }
    }

    pub fn synopsis_field(&self) -> &'static str {
        match self {
            Self::Fr => "Résumé :",
            Self::En => "Summary:",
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

    pub fn reader_prev(&self) -> &'static str {
        match self {
            Self::Fr => "Précédent",
            Self::En => "Previous",
        }
    }

    pub fn reader_next(&self) -> &'static str {
        match self {
            Self::Fr => "Suivant",
            Self::En => "Next",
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

    pub fn footer_text(&self) -> &'static str {
        match self {
            Self::Fr => "Serveur d'Ebooks léger & réactif • Axum + Leptos",
            Self::En => "Lightweight & responsive Ebook Server • Axum + Leptos",
        }
    }

    pub fn plugins_upload_title(&self) -> &'static str {
        match self {
            Self::Fr => "Installer un plugin",
            Self::En => "Install a plugin",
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

    pub fn plugins_badge_system(&self) -> &'static str {
        match self {
            Self::Fr => "Système",
            Self::En => "System",
        }
    }

    pub fn plugins_badge_custom(&self) -> &'static str {
        match self {
            Self::Fr => "Installé",
            Self::En => "Installed",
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
            Self::Fr => "Importer une Bibliothèque Calibre",
            Self::En => "Import a Calibre Library",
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
            Self::Fr => "Synchronisation Liseuse & OPDS — Ebook Server",
            Self::En => "E-Reader & OPDS Sync — Ebook Server",
        }
    }

    pub fn opds_back_to_catalog_aria(&self) -> &'static str {
        match self {
            Self::Fr => "Retour au catalogue complet",
            Self::En => "Back to the full catalog",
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
            Self::Fr => "Méthode 1 : Téléchargement direct depuis le navigateur du Kindle (Recommandé)",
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
            Self::Fr => "Tapez l'adresse de cette page : ",
            Self::En => "Type the address of this page: ",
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

    pub fn opds_kindle_address_example(&self) -> &'static str {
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
            Self::Fr => "✅ URL copiée dans le presse-papier !",
            Self::En => "✅ URL copied to the clipboard!",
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

    pub fn download_format_title(&self, format: &str) -> String {
        match self {
            Self::Fr => format!("Télécharger ({format})"),
            Self::En => format!("Download ({format})"),
        }
    }

    pub fn devices_page_title(&self) -> &'static str {
        match self {
            Self::Fr => "Gestion des Liseuses",
            Self::En => "Device management",
        }
    }

    pub fn download_book_in_format(&self, title: &str, format: &str) -> String {
        match self {
            Self::Fr => format!("Télécharger {title} au format {format}"),
            Self::En => format!("Download {title} in {format} format"),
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
                if let Some(val) = cookie.strip_prefix("calibre_lang=") {
                    if let Some(lang) = Language::from_code(val) {
                        return Ok(lang);
                    }
                }
            }
        }

        if let Some(accept) = parts.headers.get(ACCEPT_LANGUAGE).and_then(|h| h.to_str().ok()) {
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
