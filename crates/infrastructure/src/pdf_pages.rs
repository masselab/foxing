use crate::pdf_outline::pdf_outline;
use async_trait::async_trait;
use domain::{DomainError, PdfPageRenderer, PdfPageSize, TocEntry};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{render, PixmapSettings, RenderCache, RenderSettings};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};
use tokio::sync::Semaphore;
use uuid::Uuid;

const MIB: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct PdfPageLimits {
    pub concurrent_renders: usize,
    pub max_pdf_bytes: u64,
    pub max_page_pixels: u64,
    pub image_cache_bytes: u64,
    pub document_cache_bytes: u64,
    pub render_timeout: Duration,
}

impl PdfPageLimits {
    pub const DEFAULT: Self = Self {
        concurrent_renders: 2,
        max_pdf_bytes: 256 * MIB,
        max_page_pixels: 1600 * 2400,
        image_cache_bytes: 64 * MIB,
        document_cache_bytes: 96 * MIB,
        render_timeout: Duration::from_secs(30),
    };
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    bytes: u64,
    modified: Option<SystemTime>,
}

impl FileStamp {
    fn read(path: &Path) -> Result<Self, DomainError> {
        let metadata = std::fs::metadata(path)
            .map_err(|error| DomainError::StorageError(format!("PDF file unavailable: {error}")))?;
        Ok(Self {
            bytes: metadata.len(),
            modified: metadata.modified().ok(),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ImageKey {
    file_id: Uuid,
    stamp: FileStamp,
    page_index: usize,
    width_px: u32,
}

struct OpenDocument {
    file_id: Uuid,
    stamp: FileStamp,
    pdf: Arc<Pdf>,
}

#[derive(Default)]
struct Caches {
    images: VecDeque<(ImageKey, Arc<[u8]>)>,
    image_bytes: u64,
    documents: VecDeque<OpenDocument>,
    document_bytes: u64,
}

impl Caches {
    fn image(&mut self, key: &ImageKey) -> Option<Arc<[u8]>> {
        let position = self.images.iter().position(|(cached, _)| cached == key)?;
        let entry = self.images.remove(position)?;
        let image = entry.1.clone();
        self.images.push_back(entry);
        Some(image)
    }

    fn keep_image(&mut self, key: ImageKey, image: Arc<[u8]>, budget: u64) {
        let size = image.len() as u64;
        if size > budget || self.images.iter().any(|(cached, _)| *cached == key) {
            return;
        }
        while self.image_bytes + size > budget {
            let Some((_, evicted)) = self.images.pop_front() else {
                break;
            };
            self.image_bytes -= evicted.len() as u64;
        }
        self.image_bytes += size;
        self.images.push_back((key, image));
    }

    fn document(&mut self, file_id: Uuid, stamp: FileStamp) -> Option<Arc<Pdf>> {
        let position = self
            .documents
            .iter()
            .position(|open| open.file_id == file_id && open.stamp == stamp)?;
        let open = self.documents.remove(position)?;
        let pdf = open.pdf.clone();
        self.documents.push_back(open);
        Some(pdf)
    }

    fn keep_document(&mut self, file_id: Uuid, stamp: FileStamp, pdf: Arc<Pdf>, budget: u64) {
        self.forget_documents_of(file_id);
        if stamp.bytes > budget {
            return;
        }
        while self.document_bytes + stamp.bytes > budget {
            let Some(evicted) = self.documents.pop_front() else {
                break;
            };
            self.document_bytes -= evicted.stamp.bytes;
        }
        self.document_bytes += stamp.bytes;
        self.documents.push_back(OpenDocument {
            file_id,
            stamp,
            pdf,
        });
    }

    fn forget_documents_of(&mut self, file_id: Uuid) {
        let mut freed = 0;
        self.documents.retain(|open| {
            let keep = open.file_id != file_id;
            if !keep {
                freed += open.stamp.bytes;
            }
            keep
        });
        self.document_bytes -= freed;
    }

    fn evict(&mut self, file_id: Uuid) {
        self.forget_documents_of(file_id);
        let mut freed = 0;
        self.images.retain(|(key, image)| {
            let keep = key.file_id != file_id;
            if !keep {
                freed += image.len() as u64;
            }
            keep
        });
        self.image_bytes -= freed;
    }
}

pub struct HayroPdfRenderer {
    limits: PdfPageLimits,
    permits: Arc<Semaphore>,
    caches: Arc<Mutex<Caches>>,
}

impl HayroPdfRenderer {
    pub fn new(limits: PdfPageLimits) -> Self {
        Self {
            limits,
            permits: Arc::new(Semaphore::new(limits.concurrent_renders.max(1))),
            caches: Arc::new(Mutex::new(Caches::default())),
        }
    }

    fn caches(&self) -> MutexGuard<'_, Caches> {
        self.caches.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn run_blocking<T, F>(&self, work: F) -> Result<T, DomainError>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T, DomainError> + Send + 'static,
    {
        let permit =
            self.permits.clone().acquire_owned().await.map_err(|_| {
                DomainError::StorageError("PDF renderer is shutting down".to_string())
            })?;
        let task = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        });
        match tokio::time::timeout(self.limits.render_timeout, task).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(DomainError::ExtractionError(
                "The PDF page could not be rendered".to_string(),
            )),
            Err(_) => Err(DomainError::ExtractionError(
                "Rendering the PDF page took too long".to_string(),
            )),
        }
    }

    fn open(
        caches: &Mutex<Caches>,
        limits: PdfPageLimits,
        file_id: Uuid,
        path: &Path,
        stamp: FileStamp,
    ) -> Result<Arc<Pdf>, DomainError> {
        let cached = caches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .document(file_id, stamp);
        if let Some(pdf) = cached {
            return Ok(pdf);
        }
        if stamp.bytes > limits.max_pdf_bytes {
            return Err(DomainError::ValidationError(format!(
                "PDF files over {} MiB are not rendered as images",
                limits.max_pdf_bytes / MIB
            )));
        }
        let data = std::fs::read(path)
            .map_err(|error| DomainError::StorageError(format!("PDF file unavailable: {error}")))?;
        let pdf = Arc::new(Pdf::new(data).map_err(|_| {
            DomainError::ExtractionError("The PDF file could not be opened".to_string())
        })?);
        caches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keep_document(file_id, stamp, pdf.clone(), limits.document_cache_bytes);
        Ok(pdf)
    }
}

fn page_scale(size: PdfPageSize, width_px: u32, max_pixels: u64) -> Option<(f32, u16, u16)> {
    if !(size.width > 0.0 && size.height > 0.0) {
        return None;
    }
    let mut scale = width_px as f32 / size.width;
    let pixels = (size.width * scale) as u64 * (size.height * scale) as u64;
    if pixels > max_pixels {
        scale *= (max_pixels as f32 / pixels as f32).sqrt();
    }
    let width = (size.width * scale).floor();
    let height = (size.height * scale).floor();
    let fits = |side: f32| (1.0..=f32::from(u16::MAX)).contains(&side);
    (fits(width) && fits(height)).then_some((scale, width as u16, height as u16))
}

fn encode_opaque_png(width: u16, height: u16, rgba: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let pixels = rgba.as_chunks::<4>().0;
    let grayscale = pixels
        .iter()
        .all(|pixel| pixel[0] == pixel[1] && pixel[1] == pixel[2]);
    let (color, samples): (png::ColorType, Vec<u8>) = if grayscale {
        (
            png::ColorType::Grayscale,
            pixels.iter().map(|pixel| pixel[0]).collect(),
        )
    } else {
        (
            png::ColorType::Rgb,
            pixels
                .iter()
                .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
                .collect(),
        )
    };
    let mut png_bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut png_bytes, u32::from(width), u32::from(height));
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    encoder.write_header()?.write_image_data(&samples)?;
    Ok(png_bytes)
}

#[async_trait]
impl PdfPageRenderer for HayroPdfRenderer {
    async fn page_sizes(
        &self,
        file_id: Uuid,
        local_path: &Path,
    ) -> Result<Vec<PdfPageSize>, DomainError> {
        let path: PathBuf = local_path.to_path_buf();
        let caches = self.caches.clone();
        let limits = self.limits;
        self.run_blocking(move || {
            let stamp = FileStamp::read(&path)?;
            let pdf = Self::open(&caches, limits, file_id, &path, stamp)?;
            Ok(pdf
                .pages()
                .iter()
                .map(|page| {
                    let (width, height) = page.render_dimensions();
                    PdfPageSize { width, height }
                })
                .collect())
        })
        .await
    }

    async fn render_page(
        &self,
        file_id: Uuid,
        local_path: &Path,
        page_index: usize,
        width_px: u32,
    ) -> Result<Arc<[u8]>, DomainError> {
        let stamp = FileStamp::read(local_path)?;
        let key = ImageKey {
            file_id,
            stamp,
            page_index,
            width_px,
        };
        if let Some(image) = self.caches().image(&key) {
            return Ok(image);
        }
        let path: PathBuf = local_path.to_path_buf();
        let caches = self.caches.clone();
        let limits = self.limits;
        let image = self
            .run_blocking(move || {
                let pdf = Self::open(&caches, limits, file_id, &path, stamp)?;
                let page = pdf.pages().get(page_index).ok_or_else(|| {
                    DomainError::NotFound(format!("The PDF has no page {}", page_index + 1))
                })?;
                let (width, height) = page.render_dimensions();
                let (scale, _, _) = page_scale(
                    PdfPageSize { width, height },
                    width_px,
                    limits.max_page_pixels,
                )
                .ok_or_else(|| {
                    DomainError::ExtractionError("The PDF page has no drawable size".to_string())
                })?;
                let pixmap = render(
                    page,
                    &RenderCache::new(),
                    &InterpreterSettings::default(),
                    &RenderSettings::default(),
                    &PixmapSettings {
                        x_scale: scale,
                        y_scale: scale,
                        bg_color: WHITE,
                    },
                );
                let png =
                    encode_opaque_png(pixmap.width(), pixmap.height(), pixmap.data_as_u8_slice())
                        .map_err(|_| {
                        DomainError::ExtractionError(
                            "The PDF page could not be encoded".to_string(),
                        )
                    })?;
                Ok(Arc::<[u8]>::from(png))
            })
            .await?;
        self.caches()
            .keep_image(key, image.clone(), self.limits.image_cache_bytes);
        Ok(image)
    }

    async fn outline(
        &self,
        file_id: Uuid,
        local_path: &Path,
    ) -> Result<Vec<TocEntry>, DomainError> {
        let path: PathBuf = local_path.to_path_buf();
        let caches = self.caches.clone();
        let limits = self.limits;
        self.run_blocking(move || {
            let stamp = FileStamp::read(&path)?;
            let pdf = Self::open(&caches, limits, file_id, &path, stamp)?;
            Ok(pdf_outline(&pdf))
        })
        .await
    }

    fn evict_file(&self, file_id: Uuid) {
        self.caches().evict(file_id);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn a_page_is_scaled_to_the_requested_width() {
        let a4 = PdfPageSize {
            width: 595.0,
            height: 842.0,
        };
        let (_, width, height) =
            page_scale(a4, 800, PdfPageLimits::DEFAULT.max_page_pixels).unwrap();
        assert_eq!(width, 800);
        assert_eq!(height, 1132);
    }

    #[test]
    fn a_very_tall_page_is_scaled_down_to_the_pixel_budget() {
        let strip = PdfPageSize {
            width: 100.0,
            height: 20_000.0,
        };
        let (_, width, height) = page_scale(strip, 1600, 1600 * 2400).unwrap();
        assert!(u64::from(width) * u64::from(height) <= 1600 * 2400);
        assert!(width < 1600);
    }

    #[test]
    fn an_empty_page_has_no_scale() {
        let empty = PdfPageSize {
            width: 0.0,
            height: 842.0,
        };
        assert!(page_scale(empty, 800, 1600 * 2400).is_none());
    }

    #[test]
    fn a_grey_page_is_encoded_as_a_grayscale_png() {
        let grey = [200_u8, 200, 200, 255].repeat(4);
        let colour = [200_u8, 10, 10, 255].repeat(4);
        let grey_png = encode_opaque_png(2, 2, &grey).unwrap();
        let colour_png = encode_opaque_png(2, 2, &colour).unwrap();
        assert_eq!(grey_png[25], 0);
        assert_eq!(colour_png[25], 2);
    }

    #[tokio::test]
    async fn a_render_past_its_timeout_keeps_its_slot_until_it_ends() {
        let renderer = HayroPdfRenderer::new(PdfPageLimits {
            concurrent_renders: 1,
            render_timeout: Duration::from_millis(20),
            ..PdfPageLimits::DEFAULT
        });
        let late = renderer
            .run_blocking(|| {
                std::thread::sleep(Duration::from_millis(300));
                Ok(())
            })
            .await;
        assert!(late.is_err());
        assert_eq!(renderer.permits.available_permits(), 0);
        tokio::time::sleep(Duration::from_millis(600)).await;
        assert_eq!(renderer.permits.available_permits(), 1);
    }

    #[test]
    fn open_documents_stay_within_their_byte_budget() {
        let mut caches = Caches::default();
        let pdf = Arc::new(Pdf::new(minimal_pdf()).unwrap());
        let stamp = |bytes| FileStamp {
            bytes,
            modified: None,
        };
        caches.keep_document(Uuid::new_v4(), stamp(60), pdf.clone(), 100);
        caches.keep_document(Uuid::new_v4(), stamp(60), pdf.clone(), 100);
        assert_eq!(caches.documents.len(), 1);
        assert_eq!(caches.document_bytes, 60);
        caches.keep_document(Uuid::new_v4(), stamp(150), pdf, 100);
        assert_eq!(caches.documents.len(), 1);
        assert_eq!(caches.document_bytes, 60);
    }

    fn minimal_pdf() -> Vec<u8> {
        pdf_with_objects(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
        ])
    }

    pub(crate) fn pdf_with_objects(objects: &[&str]) -> Vec<u8> {
        let mut pdf = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
        }
        let xref = pdf.len();
        pdf.push_str(&format!(
            "xref\n0 {}\n0000000000 65535 f \n",
            objects.len() + 1
        ));
        for offset in offsets {
            pdf.push_str(&format!("{offset:010} 00000 n \n"));
        }
        pdf.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        ));
        pdf.into_bytes()
    }

    #[test]
    fn the_image_cache_stays_within_its_budget() {
        let mut caches = Caches::default();
        let stamp = FileStamp {
            bytes: 1,
            modified: None,
        };
        let file_id = Uuid::new_v4();
        for page_index in 0..10 {
            let key = ImageKey {
                file_id,
                stamp,
                page_index,
                width_px: 480,
            };
            caches.keep_image(key, Arc::from(vec![0_u8; 100]), 350);
        }
        assert!(caches.image_bytes <= 350);
        assert_eq!(caches.images.len(), 3);
        caches.evict(file_id);
        assert_eq!(caches.image_bytes, 0);
        assert!(caches.images.is_empty());
    }
}
