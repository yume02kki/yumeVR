use crate::keys::{PairingSoFar, hmd_pair_proof, is_same, pc_pair_proof, session_proof};
use crate::spake::{HmdSpake, start_as_hmd};
use crate::{PairKey, Pin, RESEND_NANOS, Session, Side, random_bytes};
use yume_protocol::{
    HMD_ID_SIZE, Message, PairAnswer, PairResult, PairStart, RANDOM_SIZE, SessionAnswer,
    SessionStart,
};

pub const WRONG_TRIES_FOR_A_NEW_PIN: u32 = 3;

pub struct HmdSide {
    id: [u8; HMD_ID_SIZE],
    pair_key: Option<PairKey>,
    pin: Pin,
    wrong_tries: u32,
    spake: Option<HmdSpake>,
    last_answer: Option<(PairAnswer, PairResult)>,
    hmd_random: [u8; RANDOM_SIZE],
    in_session: bool,
    last_sent_nanos: Option<u64>,
}

#[derive(Default)]
pub struct HmdAnswer {
    pub send: Option<Message>,
    pub session: Option<Session>,
    pub newly_paired: bool,
}

impl HmdSide {
    pub fn new(id: [u8; HMD_ID_SIZE], pair_key: Option<PairKey>) -> HmdSide {
        let pin = Pin::random();
        HmdSide {
            id,
            pair_key,
            pin,
            wrong_tries: 0,
            spake: Some(start_as_hmd(pin)),
            last_answer: None,
            hmd_random: random_bytes(),
            in_session: false,
            last_sent_nanos: None,
        }
    }

    pub fn id(&self) -> [u8; HMD_ID_SIZE] {
        self.id
    }

    pub fn pair_key(&self) -> Option<PairKey> {
        self.pair_key
    }

    pub fn pin_to_show(&self) -> Option<Pin> {
        match self.pair_key {
            Some(_) => None,
            None => Some(self.pin),
        }
    }

    pub fn is_in_session(&self) -> bool {
        self.in_session
    }

    pub fn the_session_was_lost(&mut self) {
        self.in_session = false;
        self.hmd_random = random_bytes();
        self.last_sent_nanos = None;
    }

    pub fn step(&mut self, now_nanos: u64) -> Option<Message> {
        if self.in_session {
            return None;
        }
        if let Some(last_sent_nanos) = self.last_sent_nanos
            && now_nanos.saturating_sub(last_sent_nanos) < RESEND_NANOS
        {
            return None;
        }
        self.last_sent_nanos = Some(now_nanos);
        Some(self.what_to_ask())
    }

    pub fn handle(&mut self, message: &Message) -> HmdAnswer {
        match message {
            Message::PairAnswer(answer) => self.handle_pair_answer(answer),
            Message::SessionAnswer(answer) => self.handle_session_answer(answer),
            _ => HmdAnswer::default(),
        }
    }

    fn what_to_ask(&mut self) -> Message {
        if self.pair_key.is_some() {
            return Message::SessionStart(SessionStart {
                hmd_id: self.id,
                hmd_random: self.hmd_random,
            });
        }
        let pin = self.pin;
        let spake = self.spake.get_or_insert_with(|| start_as_hmd(pin));
        Message::PairStart(PairStart {
            hmd_id: self.id,
            spake: spake.message,
        })
    }

    fn handle_pair_answer(&mut self, answer: &PairAnswer) -> HmdAnswer {
        if let Some((answered, result)) = &self.last_answer
            && answered == answer
        {
            return HmdAnswer {
                send: Some(Message::PairResult(*result)),
                ..HmdAnswer::default()
            };
        }
        if self.pair_key.is_some() {
            return HmdAnswer::default();
        }
        let Some(spake) = self.spake.take() else {
            return HmdAnswer::default();
        };
        let result = match self.key_the_pc_proved(spake, answer) {
            Some((key, proof)) => {
                self.pair_key = Some(key);
                self.wrong_tries = 0;
                PairResult::Paired { proof }
            }
            None => {
                self.count_a_wrong_try();
                PairResult::WrongPin
            }
        };
        self.last_answer = Some((*answer, result));
        self.last_sent_nanos = None;
        HmdAnswer {
            send: Some(Message::PairResult(result)),
            session: None,
            newly_paired: self.pair_key.is_some(),
        }
    }

    fn key_the_pc_proved(
        &self,
        spake: HmdSpake,
        answer: &PairAnswer,
    ) -> Option<(PairKey, [u8; 32])> {
        let hmd_spake = spake.message;
        let key = spake.finish(&answer.spake)?;
        let so_far = PairingSoFar {
            hmd_id: &self.id,
            hmd_spake: &hmd_spake,
            pc_spake: &answer.spake,
        };
        if !is_same(&pc_pair_proof(&key, &so_far), &answer.proof) {
            return None;
        }
        Some((key, hmd_pair_proof(&key, &so_far)))
    }

    fn count_a_wrong_try(&mut self) {
        self.wrong_tries += 1;
        if self.wrong_tries >= WRONG_TRIES_FOR_A_NEW_PIN {
            self.pin = Pin::random();
            self.wrong_tries = 0;
        }
        self.spake = Some(start_as_hmd(self.pin));
    }

    fn handle_session_answer(&mut self, answer: &SessionAnswer) -> HmdAnswer {
        let Some(key) = self.pair_key else {
            return HmdAnswer::default();
        };
        if self.in_session {
            return HmdAnswer::default();
        }
        let SessionAnswer::Started { pc_random, proof } = answer else {
            self.pair_key = None;
            self.last_sent_nanos = None;
            return HmdAnswer::default();
        };
        if !is_same(&session_proof(&key, &self.hmd_random, pc_random), proof) {
            return HmdAnswer::default();
        }
        self.in_session = true;
        HmdAnswer {
            session: Some(Session::new(&key, &self.hmd_random, pc_random, Side::Hmd)),
            ..HmdAnswer::default()
        }
    }
}
