#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    WrongPieceLength,
    Codec(String),
    BadSoundFile(String),
}
