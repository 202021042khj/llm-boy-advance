// Build-time guard (spec M5 criterion 2, §10.9.1): approvals happen only on the ROM screen
// through the APPROVAL_DECISION link message. No Tauri command may grant one, so the build
// fails if any `#[tauri::command]` function or `generate_handler!` entry looks like an
// approval command.
use std::path::Path;

const FORBIDDEN: &[&str] = &["approve", "approval", "allow", "grant", "consent", "accept", "permit", "authorize", "authorise", "confirm"];

fn scan(dir: &Path, found: &mut Vec<String>, cmds: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() { scan(&p, found, cmds); continue; }
        if p.extension().and_then(|x| x.to_str()) != Some("rs") { continue; }
        println!("cargo:rerun-if-changed={}", p.display());
        let s = std::fs::read_to_string(&p).unwrap();
        let lines: Vec<&str> = s.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if l.trim_start().starts_with("#[tauri::command") {
                // next `fn name(`
                for n in lines.iter().skip(i + 1).take(4) {
                    if let Some(pos) = n.find("fn ") { let name: String = n[pos + 3..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect(); cmds.push(name); break; }
                }
            }
        }
        if let Some(a) = s.find("generate_handler![") {
            let body = &s[a..a + s[a..].find(']').unwrap_or(0)];
            for name in body.trim_start_matches("generate_handler![").split(',') { cmds.push(name.trim().rsplit("::").next().unwrap_or("").to_string()); }
        }
    }
    for c in cmds.iter() { let l = c.to_ascii_lowercase(); if FORBIDDEN.iter().any(|f| l.contains(f)) { found.push(c.clone()); } }
}

fn main() {
    let mut found = vec![]; let mut cmds = vec![];
    scan(Path::new("src"), &mut found, &mut cmds);
    found.sort(); found.dedup();
    if !found.is_empty() {
        panic!("approval-like Tauri command(s) are not allowed (approvals come only from the ROM): {found:?}");
    }
    cmds.sort(); cmds.dedup();
    println!("cargo:rustc-env=LBA_TAURI_COMMANDS={}", cmds.join(","));
    tauri_build::build()
}
