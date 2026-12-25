use crate::BodyError;

pub const HMD_ID_SIZE: usize = 16;
pub const SPAKE_SIZE: usize = 33;
pub const PROOF_SIZE: usize = 32;
pub const RANDOM_SIZE: usize = 16;

const YES: u8 = 1;
const NO: u8 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairStart {
    pub hmd_id: [u8; HMD_ID_SIZE],
    pub spake: [u8; SPAKE_SIZE],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairAnswer {
    pub spake: [u8; SPAKE_SIZE],
    pub proof: [u8; PROOF_SIZE],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairResult {
    WrongPin,
    Paired { proof: [u8; PROOF_SIZE] },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionStart {
    pub hmd_id: [u8; HMD_ID_SIZE],
    pub hmd_random: [u8; RANDOM_SIZE],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAnswer {
    NotPaired,
    Started {
        pc_random: [u8; RANDOM_SIZE],
        proof: [u8; PROOF_SIZE],
    },
}

fn copied<const LENGTH: usize>(bytes: &[u8], start: usize) -> [u8; LENGTH] {
    let mut copy = [0; LENGTH];
    copy.copy_from_slice(&bytes[start..start + LENGTH]);
    copy
}

fn yes_or_no(byte: u8) -> Result<bool, BodyError> {
    match byte {
        YES => Ok(true),
        NO => Ok(false),
        other => Err(BodyError::NotYesOrNo(other)),
    }
}

impl PairStart {
    pub fn to_bytes(&self) -> Vec<u8> {
        [&self.hmd_id[..], &self.spake[..]].concat()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<PairStart, BodyError> {
        if bytes.len() != HMD_ID_SIZE + SPAKE_SIZE {
            return Err(BodyError::WrongLength);
        }
        Ok(PairStart {
            hmd_id: copied(bytes, 0),
            spake: copied(bytes, HMD_ID_SIZE),
        })
    }
}

impl PairAnswer {
    pub fn to_bytes(&self) -> Vec<u8> {
        [&self.spake[..], &self.proof[..]].concat()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<PairAnswer, BodyError> {
        if bytes.len() != SPAKE_SIZE + PROOF_SIZE {
            return Err(BodyError::WrongLength);
        }
        Ok(PairAnswer {
            spake: copied(bytes, 0),
            proof: copied(bytes, SPAKE_SIZE),
        })
    }
}

impl PairResult {
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            PairResult::WrongPin => [&[NO][..], &[0; PROOF_SIZE][..]].concat(),
            PairResult::Paired { proof } => [&[YES][..], &proof[..]].concat(),
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<PairResult, BodyError> {
        if bytes.len() != 1 + PROOF_SIZE {
            return Err(BodyError::WrongLength);
        }
        match yes_or_no(bytes[0])? {
            true => Ok(PairResult::Paired {
                proof: copied(bytes, 1),
            }),
            false => Ok(PairResult::WrongPin),
        }
    }
}

impl SessionStart {
    pub fn to_bytes(&self) -> Vec<u8> {
        [&self.hmd_id[..], &self.hmd_random[..]].concat()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<SessionStart, BodyError> {
        if bytes.len() != HMD_ID_SIZE + RANDOM_SIZE {
            return Err(BodyError::WrongLength);
        }
        Ok(SessionStart {
            hmd_id: copied(bytes, 0),
            hmd_random: copied(bytes, HMD_ID_SIZE),
        })
    }
}

impl SessionAnswer {
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            SessionAnswer::NotPaired => {
                [&[NO][..], &[0; RANDOM_SIZE][..], &[0; PROOF_SIZE][..]].concat()
            }
            SessionAnswer::Started { pc_random, proof } => {
                [&[YES][..], &pc_random[..], &proof[..]].concat()
            }
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<SessionAnswer, BodyError> {
        if bytes.len() != 1 + RANDOM_SIZE + PROOF_SIZE {
            return Err(BodyError::WrongLength);
        }
        match yes_or_no(bytes[0])? {
            true => Ok(SessionAnswer::Started {
                pc_random: copied(bytes, 1),
                proof: copied(bytes, 1 + RANDOM_SIZE),
            }),
            false => Ok(SessionAnswer::NotPaired),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_start_is_the_hmd_id_then_the_spake_message() {
        let start = PairStart {
            hmd_id: [1; 16],
            spake: [2; 33],
        };
        let bytes = start.to_bytes();

        assert_eq!(bytes.len(), 49);
        assert_eq!((bytes[0], bytes[15], bytes[16], bytes[48]), (1, 1, 2, 2));
        assert_eq!(PairStart::from_bytes(&bytes), Ok(start));
    }

    #[test]
    fn a_pair_answer_is_the_spake_message_then_the_proof() {
        let answer = PairAnswer {
            spake: [3; 33],
            proof: [4; 32],
        };
        let bytes = answer.to_bytes();

        assert_eq!(bytes.len(), 65);
        assert_eq!((bytes[32], bytes[33]), (3, 4));
        assert_eq!(PairAnswer::from_bytes(&bytes), Ok(answer));
    }

    #[test]
    fn a_pair_result_says_yes_with_a_proof_or_no_with_zeros() {
        let paired = PairResult::Paired { proof: [5; 32] };

        assert_eq!(paired.to_bytes()[..2], [1, 5]);
        assert_eq!(PairResult::WrongPin.to_bytes(), [0; 33]);
        assert_eq!(PairResult::from_bytes(&paired.to_bytes()), Ok(paired));
        assert_eq!(PairResult::from_bytes(&[0; 33]), Ok(PairResult::WrongPin));
    }

    #[test]
    fn a_session_start_and_its_answer_read_back_the_same() {
        let start = SessionStart {
            hmd_id: [6; 16],
            hmd_random: [7; 16],
        };
        let answer = SessionAnswer::Started {
            pc_random: [8; 16],
            proof: [9; 32],
        };

        assert_eq!(start.to_bytes().len(), 32);
        assert_eq!(answer.to_bytes().len(), 49);
        assert_eq!(SessionStart::from_bytes(&start.to_bytes()), Ok(start));
        assert_eq!(SessionAnswer::from_bytes(&answer.to_bytes()), Ok(answer));
        assert_eq!(
            SessionAnswer::from_bytes(&SessionAnswer::NotPaired.to_bytes()),
            Ok(SessionAnswer::NotPaired)
        );
    }

    #[test]
    fn wrong_lengths_and_unknown_answers_are_refused() {
        assert_eq!(PairStart::from_bytes(&[0; 48]), Err(BodyError::WrongLength));
        assert_eq!(
            PairAnswer::from_bytes(&[0; 66]),
            Err(BodyError::WrongLength)
        );
        assert_eq!(
            SessionStart::from_bytes(&[0; 31]),
            Err(BodyError::WrongLength)
        );
        assert_eq!(
            PairResult::from_bytes(&[2; 33]),
            Err(BodyError::NotYesOrNo(2))
        );
        assert_eq!(
            SessionAnswer::from_bytes(&[9; 49]),
            Err(BodyError::NotYesOrNo(9))
        );
    }
}
