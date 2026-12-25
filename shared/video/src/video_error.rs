#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoError {
    BadPictureSize,
    Codec(String),
    NoCardEncoder(String),
    Card(String),
}
