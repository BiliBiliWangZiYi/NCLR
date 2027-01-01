// F2 still saves the file
// Only the image goes through stdin
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub fn copy(width: u32, height: u32, rgba: Vec<u8>) {
    let _ = std::thread::Builder::new()
        .name("baconutil clipboard".into())
        .spawn(move || {
            if let Some(bytes) = png(width, height, &rgba)
                && !send(&bytes)
            {
                eprintln!("baconutil: screenshot clipboard unavailable");
            }
        });
}

fn pipe(command: &mut Command, bytes: &[u8]) -> bool {
    let Ok(mut child) = command.stdin(Stdio::piped()).stdout(Stdio::null()).spawn() else {
        return false;
    };
    let sent = child
        .stdin
        .take()
        .is_some_and(|mut input| input.write_all(bytes).is_ok());
    child.wait().is_ok_and(|s| s.success()) && sent
}

#[cfg(target_os = "macos")]
fn send(bytes: &[u8]) -> bool {
    let script = r#"ObjC.import('AppKit');
        const input = $.NSFileHandle.fileHandleWithStandardInput.readDataToEndOfFile;
        const img = $.NSImage.alloc.initWithData(input);
        if (img && img.isValid) {
            const pasteboard = $.NSPasteboard.generalPasteboard;
            pasteboard.clearContents;
            pasteboard.writeObjects($.NSArray.arrayWithObject(img));
        }"#;
    pipe(
        Command::new("/usr/bin/osascript").args(["-l", "JavaScript", "-e", script]),
        bytes,
    )
}

#[cfg(target_os = "windows")]
fn send(bytes: &[u8]) -> bool {
    use std::os::windows::process::CommandExt;
    let Some(root) = std::env::var_os("SystemRoot") else {
        return false;
    };
    let exe =
        std::path::PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let script = r#"
        $ErrorActionPreference = "Stop"
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        $buf = New-Object System.IO.MemoryStream
        [Console]::OpenStandardInput().CopyTo($buf)
        $buf.Position = 0
        $img = [System.Drawing.Image]::FromStream($buf)
        [System.Windows.Forms.Clipboard]::SetImage($img)
        $img.Dispose()
        $buf.Dispose()
    "#;
    pipe(
        Command::new(exe).creation_flags(0x08000000).args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-Command",
            script,
        ]),
        bytes,
    )
}

#[cfg(target_os = "linux")]
fn send(bytes: &[u8]) -> bool {
    if std::env::var_os("WAYLAND_DISPLAY").is_some()
        && pipe(Command::new("wl-copy").args(["--type", "image/png"]), bytes)
    {
        return true;
    }
    std::env::var_os("DISPLAY").is_some()
        && pipe(
            Command::new("xclip").args(["-selection", "clipboard", "-target", "image/png", "-in"]),
            bytes,
        )
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn send(_: &[u8]) -> bool {
    false
}

// The SDK doesn't have a PNG encoder so just use uncompressed DEFLATE blocks
fn png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let stride = (width as usize).checked_mul(4)?;
    if width == 0 || height == 0 || stride.checked_mul(height as usize)? != rgba.len() {
        return None;
    }
    let size = rgba.len().checked_add(height as usize)?;
    let compressed_size = size.checked_add(5 * size.div_ceil(65535) + 6)?;
    let mut output = Vec::with_capacity(compressed_size + 57);
    output.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    output.extend_from_slice(b"\0\0\0\rIHDR");
    output.extend_from_slice(&width.to_be_bytes());
    output.extend_from_slice(&height.to_be_bytes());
    output.extend_from_slice(&[8, 6, 0, 0, 0]);
    append_crc32(&mut output, 12);
    output.extend_from_slice(&u32::try_from(compressed_size).ok()?.to_be_bytes());
    let idat_start = output.len();
    output.extend_from_slice(b"IDAT\x78\x01");
    let (mut adler_sum, mut adler_accumulator) = (1u32, 0u32);
    let mut remaining = size;
    let mut block_remaining = 0usize;
    for row in rgba.chunks_exact(stride) {
        for mut data in [&[0u8][..], row] {
            while !data.is_empty() {
                if block_remaining == 0 {
                    block_remaining = remaining.min(65535);
                    output.push(u8::from(remaining == block_remaining));
                    output.extend_from_slice(&(block_remaining as u16).to_le_bytes());
                    output.extend_from_slice(&(!(block_remaining as u16)).to_le_bytes());
                }
                // Adler-32 fits 5552 bytes before the u32 can overflow
                let count = data.len().min(block_remaining).min(5552);
                for &byte in &data[..count] {
                    adler_sum += byte as u32;
                    adler_accumulator += adler_sum;
                }
                adler_sum %= 65521;
                adler_accumulator %= 65521;
                output.extend_from_slice(&data[..count]);
                data = &data[count..];
                remaining -= count;
                block_remaining -= count;
            }
        }
    }
    output.extend_from_slice(&((adler_accumulator << 16) | adler_sum).to_be_bytes());
    append_crc32(&mut output, idat_start);
    output.extend_from_slice(b"\0\0\0\0IEND\xaeB\x60\x82");
    Some(output)
}

fn append_crc32(out: &mut Vec<u8>, start: usize) {
    let table: [u32; 256] = std::array::from_fn(|i| {
        let mut x = i as u32;
        for _ in 0..8 {
            x = if x & 1 != 0 {
                0xedb88320 ^ (x >> 1)
            } else {
                x >> 1
            };
        }
        x
    });
    let mut crc = !0u32;
    for &v in &out[start..] {
        crc = table[((crc as u8) ^ v) as usize] ^ (crc >> 8);
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}
