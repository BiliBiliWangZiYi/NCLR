//! WebAssembly from its text.


// WebAssembly -------------------------------------------------------------------------------------------

/// The module's bytes, or where and what is wrong: (line, column, text), the line 0 when it isn't known.
pub(super) fn build(text: &str) -> Result<Vec<u8>, (i32, i32, String)> {
    let bytes = wat::parse_str(text).map_err(|e| {
        let all = e.to_string();
        let first = all.lines().next().unwrap_or_default().to_string();
        let mut at = all.lines().find_map(|l| l.trim_start().strip_prefix("--> ")).unwrap_or_default().rsplitn(3, ':');
        let col = at.next().and_then(|c| c.trim().parse().ok()).unwrap_or(0);
        (at.next().and_then(|l| l.trim().parse().ok()).unwrap_or(0), col, first)
    })?;
    if let Err(e) = wasmparser::Validator::new().validate_all(&bytes) {
        return Err((line_of(text, &bytes, e.offset()).unwrap_or(0), 1, e.message().to_string()));
    }
    Ok(bytes)
}

/// The line of `text` that the byte at `offset` came from, when the text is laid out as it would be printed.
pub(super) fn line_of(text: &str, bytes: &[u8], offset: u64) -> Option<i32> {
    let mut printed = String::new();
    let config = wasmprinter::Config::new();
    let mut to = wasmprinter::PrintFmtWrite(&mut printed);
    let mut line = 0;
    for (i, (at, _)) in config.offsets_and_lines(bytes, &mut String::new()).ok()?.enumerate() {
        if at.is_some_and(|at| at <= offset) {
            line = i;
        }
    }
    config.print(bytes, &mut to).ok()?;
    let squeeze = |s: &str| s.split_whitespace().collect::<String>();
    (squeeze(printed.lines().nth(line)?) == squeeze(text.lines().nth(line)?)).then_some(line as i32 + 1)
}

pub(super) fn latin(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}
