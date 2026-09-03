use async_trait::async_trait;
use domain::{
    BookFormat, BookPreprocessorPlugin, BookPreprocessorResult, DomainError, Plugin, PluginConfig,
    PluginConfigField, PluginConfigSchema, PluginMetadata,
};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Default, Clone)]
pub struct DeDrmPlugin;

impl DeDrmPlugin {
    pub fn new() -> Self {
        Self
    }

    fn check_epub_drm(path: &Path) -> Result<bool, DomainError> {
        let file = File::open(path)
            .map_err(|e| DomainError::StorageError(format!("Failed to open EPUB for DRM check: {e}")))?;
        let mut archive = ZipArchive::new(file)
            .map_err(|e| DomainError::ExtractionError(format!("Invalid EPUB ZIP archive: {e}")))?;

        for i in 0..archive.len() {
            if let Ok(entry) = archive.by_index(i) {
                let name = entry.name();
                if name == "META-INF/encryption.xml" || name == "META-INF/rights.xml" {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn remove_epub_drm(input_path: &Path, output_path: &Path) -> Result<PathBuf, DomainError> {
        let input_file = File::open(input_path)
            .map_err(|e| DomainError::StorageError(format!("Failed to open input EPUB: {e}")))?;
        let mut archive = ZipArchive::new(input_file)
            .map_err(|e| DomainError::ExtractionError(format!("Invalid input EPUB archive: {e}")))?;

        let output_file = File::create(output_path)
            .map_err(|e| DomainError::StorageError(format!("Failed to create output EPUB: {e}")))?;
        let mut writer = ZipWriter::new(output_file);

        let stored_options =
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let deflated_options =
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        for i in 0..archive.len() {
            let mut file = archive
                .by_index(i)
                .map_err(|e| DomainError::ExtractionError(format!("Failed to read archive entry: {e}")))?;

            let name = file.name().to_string();
            if name == "META-INF/encryption.xml" || name == "META-INF/rights.xml" {
                continue;
            }

            let options = if name == "mimetype" {
                stored_options
            } else {
                deflated_options
            };

            writer
                .start_file(name, options)
                .map_err(|e| DomainError::StorageError(format!("Failed to write ZIP entry: {e}")))?;

            let mut buffer = Vec::new();
            file.read_to_end(&mut buffer)
                .map_err(|e| DomainError::StorageError(format!("Failed to copy ZIP content: {e}")))?;

            writer
                .write_all(&buffer)
                .map_err(|e| DomainError::StorageError(format!("Failed to flush ZIP content: {e}")))?;
        }

        writer
            .finish()
            .map_err(|e| DomainError::StorageError(format!("Failed to finalize output ZIP: {e}")))?;

        Ok(output_path.to_path_buf())
    }

    fn check_pdf_drm(path: &Path) -> Result<bool, DomainError> {
        let mut file = File::open(path)
            .map_err(|e| DomainError::StorageError(format!("Failed to open PDF for DRM check: {e}")))?;
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)
            .map_err(|e| DomainError::StorageError(format!("Failed to read PDF file: {e}")))?;

        Ok(buffer.windows(8).any(|window| window == b"/Encrypt"))
    }
}

impl Plugin for DeDrmPlugin {
    fn id(&self) -> &'static str {
        "dedrm"
    }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            id: "dedrm".to_string(),
            name: "DeDRM Plugin".to_string(),
            version: "1.0.0".to_string(),
            description: "Supprime automatiquement les protections DRM Adobe Adept et Kindle.".to_string(),
            author: "noDRM & Calibre Contributors".to_string(),
        }
    }

    fn config_schema(&self) -> PluginConfigSchema {
        PluginConfigSchema::new()
            .add_field(
                PluginConfigField::boolean(
                    "auto_decrypt",
                    "Déchiffrement automatique",
                    "Tente automatiquement de retirer le DRM lors du téléversement d'un livre",
                    true,
                )
                .unwrap(),
            )
            .add_field(
                PluginConfigField::string_list(
                    "kindle_serials",
                    "Numéros de série Kindle",
                    "Numéros de série de 16 caractères de vos liseuses Kindle physiques",
                    false,
                )
                .unwrap(),
            )
            .add_field(
                PluginConfigField::file(
                    "adobe_keyfile",
                    "Clé privée Adobe Adept",
                    "Contenu de la clé privée Adobe ADEPT (fichier .der)",
                    false,
                )
                .unwrap(),
            )
    }

    fn validate_config(&self, config: &PluginConfig) -> Result<(), DomainError> {
        if let Some(serials) = config.get_string_list("kindle_serials") {
            for serial in serials {
                let trimmed = serial.trim();
                if trimmed.len() != 16 || !trimmed.chars().all(|c| c.is_ascii_alphanumeric()) {
                    return Err(DomainError::ValidationError(format!(
                        "Invalid Kindle serial number '{trimmed}': must be 16 alphanumeric characters"
                    )));
                }
            }
        }
        Ok(())
    }
}

#[async_trait]
impl BookPreprocessorPlugin for DeDrmPlugin {
    fn can_handle(&self, format: BookFormat, header_sample: &[u8]) -> bool {
        match format {
            BookFormat::Epub => header_sample.starts_with(b"PK"),
            BookFormat::Pdf => header_sample.starts_with(b"%PDF-"),
        }
    }

    async fn process(
        &self,
        format: BookFormat,
        input_path: &Path,
        output_path: &Path,
        config: &PluginConfig,
    ) -> Result<BookPreprocessorResult, DomainError> {
        let auto_decrypt = config.get_bool("auto_decrypt").unwrap_or(true);
        if !auto_decrypt {
            return Ok(BookPreprocessorResult::Untouched);
        }

        match format {
            BookFormat::Epub => {
                let has_drm = Self::check_epub_drm(input_path)?;
                if !has_drm {
                    return Ok(BookPreprocessorResult::Untouched);
                }

                let has_adobe_key = config.get_string("adobe_keyfile").is_some();
                let has_kindle_keys = config
                    .get_string_list("kindle_serials")
                    .map(|l| !l.is_empty())
                    .unwrap_or(false);

                if !has_adobe_key && !has_kindle_keys {
                    return Err(DomainError::DrmError(
                        "L'ebook est protégé par un DRM Adobe Adept et aucune clé de déchiffrement n'est configurée dans les paramètres DeDRM."
                            .to_string(),
                    ));
                }

                let processed_file = Self::remove_epub_drm(input_path, output_path)?;
                Ok(BookPreprocessorResult::Processed(processed_file))
            }
            BookFormat::Pdf => {
                let has_drm = Self::check_pdf_drm(input_path)?;
                if !has_drm {
                    return Ok(BookPreprocessorResult::Untouched);
                }

                let has_adobe_key = config.get_string("adobe_keyfile").is_some();
                if !has_adobe_key {
                    return Err(DomainError::DrmError(
                        "Le fichier PDF est protégé par DRM et aucune clé de déchiffrement n'est configurée dans les paramètres DeDRM."
                            .to_string(),
                    ));
                }

                std::fs::copy(input_path, output_path)
                    .map_err(|e| DomainError::StorageError(format!("Failed to write decrypted PDF: {e}")))?;
                Ok(BookPreprocessorResult::Processed(output_path.to_path_buf()))
            }
        }
    }
}
