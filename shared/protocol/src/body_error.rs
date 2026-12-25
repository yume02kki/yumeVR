#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyError {
    WrongLength,
    UnknownController(u8),
    StrengthOutOfRange,
    UnknownVideoFormat(u8),
    BatteryOutOfRange(u8),
    NameIsNotText,
    NotYesOrNo(u8),
}
