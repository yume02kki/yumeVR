//! Times are in nanoseconds, from the caller's own clock that never jumps.

mod clock;
mod connection;
mod fake_link;
mod link;
mod udp_link;

pub use clock::{ClockCheck, compare_clocks};
pub use connection::{
    Connection, DEFAULT_UDP_PORT, NetError, PING_INTERVAL_NANOS, SILENCE_LIMIT_NANOS,
};
pub use fake_link::{FakeLink, FakeNetwork};
pub use link::PacketLink;
pub use udp_link::UdpLink;
