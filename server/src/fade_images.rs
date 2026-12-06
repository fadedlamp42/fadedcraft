//! screenshots people attach to a message for Fade.
//!
//! deepseek's flash model reads images, so a person stuck on a launcher
//! screen can show it instead of describing it. the browser shrinks each
//! image before sending (`web/src/components/fade/attachImages.ts`); here the
//! bytes are checked by their magic number (never trusting the declared
//! type), stored as files under `<data>/fade-images/`, and named on the
//! message by id. only the newest few turns' images are sent back to the
//! model (`fade_history`), since every image costs tokens on every round.

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::Response;
use base64::Engine;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// images per message
pub const MAX_IMAGES_PER_MESSAGE: usize = 3;
/// bytes per image after the browser shrank it; a 1600px jpeg is well under this
pub const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;
/// what one image is assumed to cost in the history budget (deepseek does not publish its image tokenizer)
pub const ESTIMATED_TOKENS_PER_IMAGE: usize = 1_500;

fn directory(state: &AppState) -> std::path::PathBuf {
    state.config.data_directory.join("fade-images")
}

/// the image type its first bytes say it is, as (mime, extension)
pub fn sniff(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(("image/png", "png"));
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(("image/jpeg", "jpg"));
    }
    if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("image/webp", "webp"));
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(("image/gif", "gif"));
    }
    None
}

/// "data:image/png;base64,...." to its bytes, refusing anything that is not a supported image within the size cap
pub fn decode_data_url(data_url: &str) -> Result<Vec<u8>, String> {
    let (_, encoded) = data_url.split_once(";base64,").ok_or("an image must be a base64 data url")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(encoded.trim()).map_err(|_| "that image is not valid base64")?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(format!("that image is {} MB; the limit is {} MB", bytes.len() / 1_048_576, MAX_IMAGE_BYTES / 1_048_576));
    }
    sniff(&bytes).ok_or("only png, jpeg, webp and gif images can be attached")?;
    Ok(bytes)
}

/// valid image ids are the stored file names' stems: short ids, nothing that can climb out of the directory
fn is_image_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|character| character.is_ascii_alphanumeric() || character == '-')
}

/// store attached images, returning their ids in order
pub fn store(state: &AppState, data_urls: &[String]) -> Result<Vec<String>, String> {
    let folder = directory(state);
    std::fs::create_dir_all(&folder).map_err(|error| format!("could not keep the image: {error}"))?;
    data_urls
        .iter()
        .take(MAX_IMAGES_PER_MESSAGE)
        .map(|data_url| {
            let bytes = decode_data_url(data_url)?;
            let (_, extension) = sniff(&bytes).expect("decode_data_url checked the type");
            let id = crate::model::short_id();
            std::fs::write(folder.join(format!("{id}.{extension}")), &bytes).map_err(|error| format!("could not keep the image: {error}"))?;
            Ok(id)
        })
        .collect()
}

/// a stored image's bytes and type
pub fn load(state: &AppState, id: &str) -> Option<(Vec<u8>, &'static str)> {
    if !is_image_id(id) {
        return None;
    }
    ["png", "jpg", "webp", "gif"].iter().find_map(|extension| {
        let bytes = std::fs::read(directory(state).join(format!("{id}.{extension}"))).ok()?;
        let (mime, _) = sniff(&bytes)?;
        Some((bytes, mime))
    })
}

/// a stored image as the data url the model reads
pub fn data_url(state: &AppState, id: &str) -> Option<String> {
    let (bytes, mime) = load(state, id)?;
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// `GET /api/fade/images/{id}`: redraws a screenshot in a chat read back from the log
pub async fn serve(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Response> {
    let (bytes, mime) = load(&state, &id).ok_or_else(|| AppError::NotFound("no such image".into()))?;
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "private, max-age=31536000, immutable")
        .body(Body::from(bytes))
        .expect("static headers"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE_PIXEL_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

    #[test]
    fn a_png_data_url_decodes_and_is_recognized_by_its_bytes() {
        let bytes = decode_data_url(&format!("data:image/png;base64,{ONE_PIXEL_PNG}")).unwrap();
        assert_eq!(sniff(&bytes), Some(("image/png", "png")));
    }

    #[test]
    fn the_declared_type_is_not_trusted() {
        let text = base64::engine::general_purpose::STANDARD.encode("<script>alert(1)</script>");
        assert!(decode_data_url(&format!("data:image/png;base64,{text}")).unwrap_err().contains("only png"));
    }

    #[test]
    fn oversized_images_and_plain_urls_are_refused() {
        let huge = base64::engine::general_purpose::STANDARD.encode(vec![0xFFu8; MAX_IMAGE_BYTES + 10]);
        assert!(decode_data_url(&format!("data:image/jpeg;base64,{huge}")).unwrap_err().contains("limit"));
        assert!(decode_data_url("https://example.com/a.png").is_err());
    }

    #[test]
    fn image_ids_cannot_climb_out_of_the_folder() {
        assert!(is_image_id("a1b2c3d4e5"));
        assert!(!is_image_id("../fadedcraft.sqlite3"));
        assert!(!is_image_id("a/b"));
        assert!(!is_image_id(""));
    }
}
