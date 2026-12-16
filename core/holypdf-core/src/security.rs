//! Adding and removing a PDF's password.

use std::collections::BTreeMap;
use std::sync::Arc;

use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
use lopdf::{Document, LoadOptions, Object, StringFormat};

use crate::{PdfError, file_from_fd, load_editable, save_document};

/// Writes a copy of the PDF that needs `password` to open, encrypted with AES-256.
#[uniffi::export]
pub fn encrypt(input_fd: i32, output_fd: i32, password: String) -> Result<(), PdfError> {
    let input = file_from_fd(input_fd)?;
    let output = file_from_fd(output_fd)?;
    if password.is_empty() {
        return Err(PdfError::InvalidInput {
            reason: "the password is empty".into(),
        });
    }
    let mut document = load_editable(input)?;
    if document.trailer.get(b"ID").is_err() {
        let id = Object::String(random_bytes::<16>()?.to_vec(), StringFormat::Hexadecimal);
        document.trailer.set("ID", vec![id.clone(), id]);
    }
    let file_key = random_bytes::<32>()?;
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &file_key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: &password,
        user_password: &password,
        permissions: Permissions::all(),
    })
    .map_err(|error| PdfError::InvalidInput {
        reason: error.to_string(),
    })?;
    document
        .encrypt(&state)
        .map_err(|error| PdfError::InvalidInput {
            reason: error.to_string(),
        })?;
    save_document(&mut document, output)?;
    Ok(())
}

/// Writes a copy of the password-protected PDF that opens without a password.
#[uniffi::export]
pub fn decrypt(input_fd: i32, output_fd: i32, password: String) -> Result<(), PdfError> {
    let input = file_from_fd(input_fd)?;
    let output = file_from_fd(output_fd)?;
    let mut document = Document::load_from_with_options(
        input,
        LoadOptions::with_password(&password),
    )
    .map_err(|error| match error {
        lopdf::Error::Decryption(_) | lopdf::Error::InvalidPassword => PdfError::WrongPassword,
        lopdf::Error::IO(error) => error.into(),
        _ => PdfError::InvalidPdf,
    })?;
    if !document.was_encrypted() && !document.is_encrypted() {
        return Err(PdfError::InvalidInput {
            reason: "this PDF has no password".into(),
        });
    }
    if document.is_encrypted() {
        document
            .decrypt(&password)
            .map_err(|_| PdfError::WrongPassword)?;
    }
    if let Ok(id) = document
        .trailer
        .get(b"Encrypt")
        .and_then(Object::as_reference)
    {
        document.objects.remove(&id);
    }
    document.trailer.remove(b"Encrypt");
    save_document(&mut document, output)?;
    Ok(())
}

fn random_bytes<const N: usize>() -> Result<[u8; N], PdfError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|error| PdfError::Io {
        reason: format!("no randomness available: {error}"),
    })?;
    Ok(bytes)
}
