use domain::{DomainError, ExtractedCover, MetadataSource, UpstreamFailure, UpstreamProblem};
use image::{ImageFormat, ImageReader, Limits};
use std::io::Cursor;

const MAX_COVER_SIDE: u32 = 8000;
const MAX_DECODE_BYTES: u64 = 256 * 1024 * 1024;

fn invalid(source: MetadataSource, detail: String) -> DomainError {
    DomainError::Upstream(UpstreamFailure {
        source,
        problem: UpstreamProblem::InvalidResponse,
        status: None,
        detail,
    })
}

fn decodes(data: &[u8], format: ImageFormat) -> Result<(), image::ImageError> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_COVER_SIDE);
    limits.max_image_height = Some(MAX_COVER_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    reader.limits(limits);
    reader.decode().map(drop)
}

pub async fn validated_cover(
    source: MetadataSource,
    data: Vec<u8>,
) -> Result<ExtractedCover, DomainError> {
    let format = image::guess_format(&data)
        .map_err(|_| invalid(source, "cover is not an image".to_string()))?;
    let (mime_type, extension) = match format {
        ImageFormat::Jpeg => ("image/jpeg", "jpg"),
        ImageFormat::Png => ("image/png", "png"),
        ImageFormat::WebP => ("image/webp", "webp"),
        other => {
            return Err(invalid(
                source,
                format!("cover format {other:?} is not JPEG, PNG or WebP"),
            ))
        }
    };
    let data = tokio::task::spawn_blocking(move || decodes(&data, format).map(|()| data))
        .await
        .map_err(|error| DomainError::Internal(format!("Cover check stopped: {error}")))?
        .map_err(|error| invalid(source, format!("cover cannot be decoded: {error}")))?;
    Ok(ExtractedCover {
        data,
        mime_type: mime_type.to_string(),
        extension: extension.to_string(),
    })
}
