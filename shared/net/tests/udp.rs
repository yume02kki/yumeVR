use std::net::SocketAddr;
use std::thread::sleep;
use std::time::Duration;
use yume_common::{ControllerState, Pose};
use yume_net::{Connection, UdpLink};
use yume_protocol::{Controller, Message, PoseMessage, Vibration};

const SECOND: u64 = 1_000_000_000;

fn start_pc() -> (Connection, SocketAddr) {
    let link = UdpLink::listen(0).unwrap();
    let address = SocketAddr::from(([127, 0, 0, 1], link.local_port().unwrap()));
    (Connection::new(Box::new(link)), address)
}

fn start_hmd(pc_address: SocketAddr) -> Connection {
    Connection::new(Box::new(UdpLink::connect(pc_address).unwrap()))
}

fn wait_for_message(connection: &mut Connection, now_nanos: u64) -> Message {
    for _ in 0..1000 {
        if let Some(received) = connection.poll(now_nanos).unwrap() {
            return received.message;
        }
        sleep(Duration::from_millis(1));
    }
    panic!("no message arrived within a second");
}

fn pose() -> Message {
    Message::Pose(PoseMessage {
        left_input: ControllerState::RELEASED,
        right_input: ControllerState::RELEASED,
        head: Some(Pose::IDENTITY),
        left_controller: None,
        right_controller: None,
    })
}

fn vibration() -> Message {
    Message::Vibration(Vibration {
        controller: Controller::Right,
        strength: 0.5,
        length_millis: 20,
    })
}

#[test]
fn two_sides_connect_talk_disconnect_and_reconnect_over_real_udp() {
    let (mut pc, pc_address) = start_pc();
    assert!(!pc.is_connected(0));

    let mut hmd = start_hmd(pc_address);
    hmd.send(&pose(), 0).unwrap();
    assert_eq!(wait_for_message(&mut pc, 0), pose());
    assert!(pc.is_connected(0));

    pc.send(&vibration(), 0).unwrap();
    assert_eq!(wait_for_message(&mut hmd, 0), vibration());

    drop(hmd);
    assert!(!pc.is_connected(3 * SECOND));

    let mut new_hmd = start_hmd(pc_address);
    new_hmd.send(&pose(), 4 * SECOND).unwrap();
    assert_eq!(wait_for_message(&mut pc, 4 * SECOND), pose());
    assert!(pc.is_connected(4 * SECOND));

    pc.send(&vibration(), 4 * SECOND).unwrap();
    assert_eq!(wait_for_message(&mut new_hmd, 4 * SECOND), vibration());
}
