use yume_audio::{Sound, SoundDecoder, SoundEncoder, read_wav, write_wav};

fn main() {
    let mut arguments = std::env::args().skip(1);
    let (Some(from), Some(to)) = (arguments.next(), arguments.next()) else {
        println!("usage: round_trip <in.wav> <out.wav>");
        return;
    };
    let bytes = match std::fs::read(&from) {
        Ok(bytes) => bytes,
        Err(error) => return println!("could not read {from}: {error}"),
    };
    let sound = match read_wav(&bytes) {
        Ok(sound) => sound,
        Err(error) => return println!("could not use {from}: {error:?}"),
    };
    let mut encoder = SoundEncoder::new(sound.channels).unwrap();
    let mut decoder = SoundDecoder::new(sound.channels).unwrap();
    let mut rebuilt = Vec::new();
    let mut compressed_bytes = 0;
    for piece in sound.samples.chunks_exact(sound.channels.piece_length()) {
        let opus = encoder.encode(piece).unwrap();
        compressed_bytes += opus.len();
        rebuilt.extend(decoder.decode(&opus).unwrap());
    }
    let rebuilt = Sound {
        channels: sound.channels,
        samples: rebuilt,
    };
    if let Err(error) = std::fs::write(&to, write_wav(&rebuilt)) {
        return println!("could not write {to}: {error}");
    }
    println!(
        "{} bytes of sound became {compressed_bytes} bytes of Opus and were rebuilt into {to}",
        rebuilt.samples.len() * 2
    );
}
