use std::{hint::black_box, time::Instant};

#[derive(PartialEq, Eq)]
enum SystemEncoding { Utf8, Unicode }

struct SourceScan<'a> {
    bytes: &'a [u8],
    has_cr: bool,
    largest_byte: u8,
}

fn scan_source(bytes: &[u8], encoding: SystemEncoding) -> SourceScan<'_> {
    if encoding == SystemEncoding::Unicode {
        let end = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .position(|&unit| u16::from_ne_bytes(unit) == 0x1a)
            .map_or(bytes.len(), |index| index * 2);
        return SourceScan {
            bytes: &bytes[..end],
            has_cr: false,
            largest_byte: 0,
        };
    }
    let mut has_cr = false;
    let mut largest_byte = 0;
    for (index, &byte) in bytes.iter().enumerate() {
        if byte == 0x1a {
            return SourceScan {
                bytes: &bytes[..index],
                has_cr,
                largest_byte,
            };
        }
        has_cr |= byte == b'\r';
        largest_byte = largest_byte.max(byte);
    }
    SourceScan {
        bytes,
        has_cr,
        largest_byte,
    }
}

fn normalise_source_lines<T: ?Sized>(
    mut rest: &T,
    next: impl Fn(&T) -> Option<(&T, &T)>,
    mut write: impl FnMut(&T, bool),
) {
    while let Some((line, tail)) = next(rest) {
        write(line, true);
        rest = tail;
    }
    write(rest, false);
}

fn normalise_utf8_newlines(text: &str) -> String {
    let mut normalised = String::with_capacity(text.len());
    normalise_source_lines(
        text,
        |text| {
            let (line, tail) = text.split_once('\r')?;
            Some((line, tail.strip_prefix('\n').unwrap_or(tail)))
        },
        |chunk, newline| {
            normalised.push_str(chunk);
            if newline {
                normalised.push('\n');
            }
        },
    );
    normalised
}


fn borrowed_scalar(bytes: &[u8]) -> usize {
    let scan = scan_source(bytes, SystemEncoding::Utf8);
    let validated = std::str::from_utf8(scan.bytes).unwrap();
    let text = validated.strip_prefix('\u{feff}').unwrap_or(validated);
    if scan.has_cr { normalise_utf8_newlines(text).len() } else { text.len() }
}

fn borrowed_chunked(bytes: &[u8]) -> usize {
    let eof = bytes.iter().position(|&byte| byte == 0x1a).unwrap_or(bytes.len());
    let validated = std::str::from_utf8(&bytes[..eof]).unwrap();
    let text = validated.strip_prefix('\u{feff}').unwrap_or(validated);
    if text.contains('\r') { normalise_utf8_newlines(text).len() } else { text.len() }
}

fn borrowed_chunks(bytes: &[u8]) -> usize {
    let mut eof = bytes.len();
    let mut has_cr = false;
    for (index, chunk) in bytes.chunks(256).enumerate() {
        if chunk.contains(&0x1a) {
            let at = chunk.iter().position(|&byte| byte == 0x1a).unwrap();
            eof = index * 256 + at;
            has_cr |= chunk[..at].contains(&b'\r');
            break;
        }
        has_cr |= chunk.contains(&b'\r');
    }
    let validated = std::str::from_utf8(&bytes[..eof]).unwrap();
    let text = validated.strip_prefix('\u{feff}').unwrap_or(validated);
    if has_cr { normalise_utf8_newlines(text).len() } else { text.len() }
}

fn main() {
    for size in [4_096, 65_536, 1_048_576] {
        let repeats = 192 * 1024 * 1024 / size;
        for (kind, line) in [("ascii", "set hello world\n"), ("utf8", "set hello café\n"), ("crlf", "set hello café\r\n")] {
            let text = line.repeat(size / line.len());
            let bytes = text.as_bytes();
            let expected = borrowed_chunked(bytes);
            for (algorithm, run) in [("scalar", borrowed_scalar as fn(&[u8]) -> usize), ("separate", borrowed_chunked), ("chunks", borrowed_chunks)] {
                assert_eq!(run(bytes), expected);
                let start = Instant::now();
                let mut sum = 0;
                for _ in 0..repeats {
                    sum ^= black_box(run(black_box(bytes)));
                }
                black_box(sum);
                println!("{size}\t{kind}\t{algorithm}\t{:.2}", start.elapsed().as_secs_f64() * 1000.);
            }
        }
    }
}
