use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("camera non trovata: {0}")]
    CameraNotFound(String),
    #[error("controllo non supportato da questa camera: {0}")]
    Unsupported(&'static str),
    #[error("nickname già usato da un'altra camera collegata")]
    NicknameInUse,
    #[error("permesso negato: {0}")]
    PermissionDenied(String),
    #[error("errore del sistema: {0}")]
    Os(String),
    #[error("errore di lettura o scrittura file: {0}")]
    Io(#[from] std::io::Error),
    #[error("profilo non valido: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
