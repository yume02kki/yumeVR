use crate::keys::{PairingSoFar, hmd_pair_proof, is_same, pc_pair_proof, session_proof};
use crate::spake::answer_as_pc;
use crate::{PairKey, Pin, RESEND_NANOS, Session, Side, StoredKey, random_bytes};
use yume_protocol::{
    HMD_ID_SIZE, Message, PROOF_SIZE, PairAnswer, PairResult, PairStart, RANDOM_SIZE,
    SessionAnswer, SessionStart,
};

const MOST_RESENDS: u32 = 20;

pub struct PcSide {
    paired: Vec<StoredKey>,
    asking: Option<PairStart>,
    answered: Option<Answered>,
    finished: Option<PairStart>,
    wrong_tries: u32,
    session: Option<StartedSession>,
}

struct Answered {
    start: PairStart,
    answer: PairAnswer,
    key: PairKey,
    last_sent_nanos: u64,
    resends: u32,
}

struct StartedSession {
    hmd_id: [u8; HMD_ID_SIZE],
    hmd_random: [u8; RANDOM_SIZE],
    answer: SessionAnswer,
}

#[derive(Default)]
pub struct PcAnswer {
    pub send: Option<Message>,
    pub session: Option<Session>,
    pub newly_paired: bool,
}

impl PcSide {
    pub fn new(paired: Vec<StoredKey>) -> PcSide {
        PcSide {
            paired,
            asking: None,
            answered: None,
            finished: None,
            wrong_tries: 0,
            session: None,
        }
    }

    pub fn paired(&self) -> &[StoredKey] {
        &self.paired
    }

    pub fn forget_every_hmd(&mut self) {
        self.paired.clear();
        self.session = None;
    }

    pub fn the_session_ended(&mut self) {
        self.session = None;
    }

    pub fn is_waiting_for_a_pin(&self) -> bool {
        self.asking.is_some() && self.answered.is_none()
    }

    pub fn wrong_tries(&self) -> u32 {
        self.wrong_tries
    }

    pub fn type_pin(&mut self, pin: Pin, now_nanos: u64) -> Option<Message> {
        if self.answered.is_some() {
            return None;
        }
        let start = self.asking?;
        let Some((pc_spake, key)) = answer_as_pc(pin, &start.spake) else {
            self.asking = None;
            return None;
        };
        let so_far = PairingSoFar {
            hmd_id: &start.hmd_id,
            hmd_spake: &start.spake,
            pc_spake: &pc_spake,
        };
        let answer = PairAnswer {
            spake: pc_spake,
            proof: pc_pair_proof(&key, &so_far),
        };
        self.answered = Some(Answered {
            start,
            answer,
            key,
            last_sent_nanos: now_nanos,
            resends: 0,
        });
        Some(Message::PairAnswer(answer))
    }

    pub fn step(&mut self, now_nanos: u64) -> Option<Message> {
        let answered = self.answered.as_mut()?;
        if now_nanos.saturating_sub(answered.last_sent_nanos) < RESEND_NANOS {
            return None;
        }
        if answered.resends >= MOST_RESENDS {
            self.answered = None;
            self.asking = None;
            return None;
        }
        answered.last_sent_nanos = now_nanos;
        answered.resends += 1;
        Some(Message::PairAnswer(answered.answer))
    }

    pub fn handle(&mut self, message: &Message, session_is_alive: bool) -> PcAnswer {
        match message {
            Message::PairStart(start) => {
                self.handle_pair_start(start);
                PcAnswer::default()
            }
            Message::PairResult(result) => self.handle_pair_result(result),
            Message::SessionStart(start) => self.handle_session_start(start, session_is_alive),
            _ => PcAnswer::default(),
        }
    }

    fn handle_pair_start(&mut self, start: &PairStart) {
        if self.finished == Some(*start) {
            return;
        }
        if let Some(answered) = &self.answered {
            if answered.start == *start {
                return;
            }
            self.answered = None;
        }
        self.asking = Some(*start);
    }

    fn handle_pair_result(&mut self, result: &PairResult) -> PcAnswer {
        let Some(answered) = &self.answered else {
            return PcAnswer::default();
        };
        let start = answered.start;
        let newly_paired = match result {
            PairResult::Paired { proof } => {
                if !answered.the_hmd_proved_it(proof) {
                    return PcAnswer::default();
                }
                let key = answered.key;
                self.remember(start.hmd_id, key);
                self.wrong_tries = 0;
                true
            }
            PairResult::WrongPin => {
                self.wrong_tries += 1;
                false
            }
        };
        self.finished = Some(start);
        self.answered = None;
        self.asking = None;
        PcAnswer {
            newly_paired,
            ..PcAnswer::default()
        }
    }

    fn remember(&mut self, hmd_id: [u8; HMD_ID_SIZE], key: PairKey) {
        self.paired.retain(|stored| stored.hmd_id != hmd_id);
        self.paired.push(StoredKey { hmd_id, key });
    }

    fn key_of(&self, hmd_id: &[u8; HMD_ID_SIZE]) -> Option<PairKey> {
        for stored in &self.paired {
            if stored.hmd_id == *hmd_id {
                return Some(stored.key);
            }
        }
        None
    }

    fn handle_session_start(&mut self, start: &SessionStart, session_is_alive: bool) -> PcAnswer {
        let Some(key) = self.key_of(&start.hmd_id) else {
            return send(Message::SessionAnswer(SessionAnswer::NotPaired));
        };
        if let Some(session) = &self.session {
            if session.hmd_id == start.hmd_id && session.hmd_random == start.hmd_random {
                return send(Message::SessionAnswer(session.answer));
            }
            if session_is_alive {
                return PcAnswer::default();
            }
        }
        let pc_random = random_bytes();
        let answer = SessionAnswer::Started {
            pc_random,
            proof: session_proof(&key, &start.hmd_random, &pc_random),
        };
        self.session = Some(StartedSession {
            hmd_id: start.hmd_id,
            hmd_random: start.hmd_random,
            answer,
        });
        PcAnswer {
            send: Some(Message::SessionAnswer(answer)),
            session: Some(Session::new(&key, &start.hmd_random, &pc_random, Side::Pc)),
            newly_paired: false,
        }
    }
}

impl Answered {
    fn the_hmd_proved_it(&self, proof: &[u8; PROOF_SIZE]) -> bool {
        let so_far = PairingSoFar {
            hmd_id: &self.start.hmd_id,
            hmd_spake: &self.start.spake,
            pc_spake: &self.answer.spake,
        };
        is_same(&hmd_pair_proof(&self.key, &so_far), proof)
    }
}

fn send(message: Message) -> PcAnswer {
    PcAnswer {
        send: Some(message),
        ..PcAnswer::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HmdSide, WRONG_TRIES_FOR_A_NEW_PIN};
    use yume_protocol::MessageType;

    const ID: [u8; 16] = [4; 16];

    fn new_sides() -> (HmdSide, PcSide) {
        (HmdSide::new(ID, None), PcSide::new(Vec::new()))
    }

    fn try_pin(hmd: &mut HmdSide, pc: &mut PcSide, pin: Pin) -> bool {
        let start = hmd.step(0).unwrap();
        pc.handle(&start, false);
        let answer = pc.type_pin(pin, 0).unwrap();
        let result = hmd.handle(&answer).send.unwrap();
        pc.handle(&result, false).newly_paired
    }

    fn pair(hmd: &mut HmdSide, pc: &mut PcSide) {
        let pin = hmd.pin_to_show().unwrap();
        assert!(try_pin(hmd, pc, pin));
    }

    fn a_wrong_pin_for(hmd: &HmdSide) -> Pin {
        match hmd.pin_to_show().unwrap().as_text().as_str() {
            "0000" => Pin::from_text("1111").unwrap(),
            _ => Pin::from_text("0000").unwrap(),
        }
    }

    fn start_session(hmd: &mut HmdSide, pc: &mut PcSide) -> (Session, Session) {
        let start = hmd.step(1_000_000_000).unwrap();
        let pc_answer = pc.handle(&start, false);
        let hmd_answer = hmd.handle(&pc_answer.send.unwrap());
        (hmd_answer.session.unwrap(), pc_answer.session.unwrap())
    }

    #[test]
    fn the_right_pin_pairs_both_sides() {
        let (mut hmd, mut pc) = new_sides();

        pair(&mut hmd, &mut pc);

        assert!(hmd.pair_key().unwrap() == pc.paired()[0].key);
        assert_eq!(pc.paired()[0].hmd_id.to_vec(), ID.to_vec());
        assert_eq!(hmd.pin_to_show(), None);
        assert!(!pc.is_waiting_for_a_pin());
    }

    #[test]
    fn the_pc_waits_for_a_pin_once_an_hmd_asks() {
        let (mut hmd, mut pc) = new_sides();
        assert!(!pc.is_waiting_for_a_pin());

        pc.handle(&hmd.step(0).unwrap(), false);

        assert!(pc.is_waiting_for_a_pin());
    }

    #[test]
    fn a_wrong_pin_is_refused_on_both_sides() {
        let (mut hmd, mut pc) = new_sides();
        let wrong = a_wrong_pin_for(&hmd);

        assert!(!try_pin(&mut hmd, &mut pc, wrong));

        assert!(hmd.pair_key().is_none());
        assert!(pc.paired().is_empty());
        assert_eq!(pc.wrong_tries(), 1);
    }

    #[test]
    fn the_right_pin_still_works_after_a_wrong_one() {
        let (mut hmd, mut pc) = new_sides();
        let wrong = a_wrong_pin_for(&hmd);
        try_pin(&mut hmd, &mut pc, wrong);

        pair(&mut hmd, &mut pc);

        assert_eq!(pc.paired().len(), 1);
    }

    #[test]
    fn a_few_wrong_tries_make_a_new_pin() {
        let (mut hmd, mut pc) = new_sides();
        let first_pin = hmd.pin_to_show().unwrap();
        let mut saw_a_new_pin = false;

        for _ in 0..WRONG_TRIES_FOR_A_NEW_PIN * 4 {
            let wrong = a_wrong_pin_for(&hmd);
            try_pin(&mut hmd, &mut pc, wrong);
            saw_a_new_pin |= hmd.pin_to_show().unwrap() != first_pin;
        }

        assert!(saw_a_new_pin);
    }

    #[test]
    fn a_pair_answer_that_arrives_twice_is_not_a_second_try() {
        let (mut hmd, mut pc) = new_sides();
        let wrong = a_wrong_pin_for(&hmd);
        pc.handle(&hmd.step(0).unwrap(), false);
        let answer = pc.type_pin(wrong, 0).unwrap();
        let pin_before = hmd.pin_to_show();

        for _ in 0..10 {
            let result = hmd.handle(&answer).send.unwrap();
            assert_eq!(result, Message::PairResult(PairResult::WrongPin));
        }

        assert_eq!(hmd.pin_to_show(), pin_before);
    }

    #[test]
    fn the_pc_sends_its_answer_again_until_the_result_arrives() {
        let (mut hmd, mut pc) = new_sides();
        let pin = hmd.pin_to_show().unwrap();
        pc.handle(&hmd.step(0).unwrap(), false);
        let first = pc.type_pin(pin, 0).unwrap();
        hmd.handle(&first);

        assert_eq!(pc.step(100_000_000), None);
        let again = pc.step(600_000_000).unwrap();
        let result = hmd.handle(&again).send.unwrap();

        assert_eq!(again, first);
        assert!(pc.handle(&result, false).newly_paired);
        assert_eq!(pc.step(2_000_000_000), None);
    }

    #[test]
    fn a_paired_hmd_starts_a_session_without_a_pin() {
        let (mut hmd, mut pc) = new_sides();
        pair(&mut hmd, &mut pc);
        let key = hmd.pair_key();
        let mut hmd_after_restart = HmdSide::new(ID, key);

        let (hmd_session, mut pc_session) = start_session(&mut hmd_after_restart, &mut pc);

        let sealed = hmd_session.seal(MessageType::Pose, 1, 0, b"pose");
        assert_eq!(
            pc_session.open(MessageType::Pose, 1, 0, &sealed),
            Some(b"pose".to_vec())
        );
        assert!(hmd_after_restart.is_in_session());
        assert_eq!(hmd_after_restart.step(9_000_000_000), None);
    }

    #[test]
    fn an_hmd_the_pc_does_not_know_is_told_so_and_pairs_again() {
        let (mut hmd, mut pc) = new_sides();
        pair(&mut hmd, &mut pc);
        pc.forget_every_hmd();

        let start = hmd.step(1_000_000_000).unwrap();
        let answer = pc.handle(&start, false).send.unwrap();
        hmd.handle(&answer);

        assert_eq!(answer, Message::SessionAnswer(SessionAnswer::NotPaired));
        assert!(hmd.pin_to_show().is_some());
        assert_eq!(
            hmd.step(1_000_000_000).unwrap().message_type(),
            MessageType::PairStart
        );
    }

    #[test]
    fn the_same_session_start_gets_the_same_answer() {
        let (mut hmd, mut pc) = new_sides();
        pair(&mut hmd, &mut pc);
        let start = hmd.step(1_000_000_000).unwrap();

        let first = pc.handle(&start, false);
        let second = pc.handle(&start, true);

        assert_eq!(first.send, second.send);
        assert!(second.session.is_none());
    }

    #[test]
    fn a_new_session_start_waits_while_the_old_session_is_alive() {
        let (mut hmd, mut pc) = new_sides();
        pair(&mut hmd, &mut pc);
        start_session(&mut hmd, &mut pc);
        hmd.the_session_was_lost();
        let start = hmd.step(5_000_000_000).unwrap();

        assert!(pc.handle(&start, true).send.is_none());
        assert!(pc.handle(&start, false).session.is_some());
    }

    #[test]
    fn a_session_answer_with_a_wrong_proof_is_ignored() {
        let (mut hmd, mut pc) = new_sides();
        pair(&mut hmd, &mut pc);
        let forged = Message::SessionAnswer(SessionAnswer::Started {
            pc_random: [1; 16],
            proof: [2; 32],
        });

        hmd.step(1_000_000_000);
        let answer = hmd.handle(&forged);

        assert!(answer.session.is_none());
        assert!(!hmd.is_in_session());
    }

    #[test]
    fn a_pair_result_with_a_wrong_proof_does_not_pair() {
        let (mut hmd, mut pc) = new_sides();
        let pin = hmd.pin_to_show().unwrap();
        pc.handle(&hmd.step(0).unwrap(), false);
        pc.type_pin(pin, 0).unwrap();
        let forged = Message::PairResult(PairResult::Paired { proof: [0; 32] });

        assert!(!pc.handle(&forged, false).newly_paired);
        assert!(pc.paired().is_empty());
    }
}
