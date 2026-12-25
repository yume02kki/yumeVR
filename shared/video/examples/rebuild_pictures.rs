use std::fs;
use std::path::{Path, PathBuf};
use yume_video::{Decoder, Encoder, EncoderSettings, Picture};

const SETTINGS: EncoderSettings = EncoderSettings {
    bits_per_second: 5_000_000,
    frames_per_second: 90.0,
    frames_between_keyframes: 90,
};

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    if arguments.len() != 3 {
        println!("usage: rebuild_pictures <folder of pictures> <folder for results>");
        return;
    }
    let results_folder = Path::new(&arguments[2]);
    fs::create_dir_all(results_folder).expect("could not create the folder for results");

    let mut encoder = Encoder::new(SETTINGS).expect("could not start the encoder");
    let mut decoder = Decoder::new().expect("could not start the decoder");
    for path in ppm_files_in(Path::new(&arguments[1])) {
        let original = read_ppm(&path).expect("not a binary .ppm with even sides");
        let frame = encoder.encode(&original).expect("could not compress");
        let decoded = decoder.decode(&frame.h264).expect("could not decompress");
        let rebuilt = decoded.expect("the decoder gave no picture");

        let name = path.file_name().expect("a file has a name");
        write_ppm(&results_folder.join(name), &rebuilt);
        println!(
            "{}: {} bytes became {}, keyframe: {}, average difference: {:.2} of 255",
            name.to_string_lossy(),
            original.rgb().len(),
            frame.h264.len(),
            frame.is_keyframe,
            original.average_difference(&rebuilt).unwrap_or(f64::NAN),
        );
    }
}

fn ppm_files_in(folder: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(folder).expect("could not open the folder of pictures") {
        let path = entry.expect("could not read a folder entry").path();
        if path.extension().is_some_and(|extension| extension == "ppm") {
            paths.push(path);
        }
    }
    paths.sort();
    paths
}

fn read_ppm(path: &Path) -> Option<Picture> {
    let bytes = fs::read(path).ok()?;
    let mut position = 0;
    let kind = next_word(&bytes, &mut position)?;
    let width = next_word(&bytes, &mut position)?.parse().ok()?;
    let height = next_word(&bytes, &mut position)?.parse().ok()?;
    let brightest = next_word(&bytes, &mut position)?;
    if kind != "P6" || brightest != "255" {
        return None;
    }
    let pixels = bytes.get(position + 1..)?.to_vec();
    Picture::new(width, height, pixels).ok()
}

fn next_word(bytes: &[u8], position: &mut usize) -> Option<String> {
    while bytes.get(*position)?.is_ascii_whitespace() {
        *position += 1;
    }
    let start = *position;
    while !bytes.get(*position)?.is_ascii_whitespace() {
        *position += 1;
    }
    String::from_utf8(bytes[start..*position].to_vec()).ok()
}

fn write_ppm(path: &Path, picture: &Picture) {
    let mut bytes = format!("P6\n{} {}\n255\n", picture.width(), picture.height()).into_bytes();
    bytes.extend_from_slice(picture.rgb());
    fs::write(path, bytes).expect("could not write a rebuilt picture");
}
