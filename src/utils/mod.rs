pub mod backup;
pub mod logging;

pub use logging::{data_dir, log};

/// Written by the panic hook in main.
pub fn crash_file() -> std::path::PathBuf {
    data_dir().join("crash.txt")
}

/// The panic hook: what panicked and where, with the version and time, over any earlier crash.
pub fn crash_hook(info: &std::panic::PanicHookInfo) {
    let text = format!("Kestrel {} crashed on {}.\n{info}\n", env!("CARGO_PKG_VERSION"), crate::system::local_time());
    let _ = std::fs::write(crash_file(), text);
}

/// The latest crash report, if Kestrel ever crashed here.
pub fn last_crash() -> Option<String> {
    std::fs::read_to_string(crash_file()).ok().filter(|t| !t.trim().is_empty())
}

/// Writes a temporary file and renames it over the old one, so a crash or power cut mid-write never leaves a
/// half-written settings file.
pub fn write_atomic(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data).and_then(|()| std::fs::rename(&tmp, path))
}

/// String value for `key` in a flat JSON object (Epic manifests, NVIDIA's driver lookup): the first match.
pub fn json_str(text: &str, key: &str) -> Option<String> {
    let start = text.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = text[start..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

#[cfg(test)]
mod crash_tests {
    #[test]
    #[ignore = "writes crash.txt in Kestrel's folder, then removes it"]
    fn crash_hook_writes_the_panic() {
        let earlier = super::last_crash();
        std::panic::set_hook(Box::new(super::crash_hook));
        let _ = std::panic::catch_unwind(|| panic!("test crash"));
        let _ = std::panic::take_hook();
        let text = super::last_crash().expect("no crash.txt");
        eprintln!("{text}");
        assert!(text.contains("crashed on") && text.contains("test crash") && text.contains("mod.rs"));
        match earlier {
            Some(t) => std::fs::write(super::crash_file(), t).unwrap(),
            None => std::fs::remove_file(super::crash_file()).unwrap(),
        }
    }
}
