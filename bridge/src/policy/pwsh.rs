//! PowerShell front end (spec §10.8.4 step 2–3), pure Rust so it is tested on every OS.
//! This is the conservative tokenizer the spec allows when the `pwsh` AST helper is not
//! available: it recognises statements, pipelines, `&`/`.` invocation, `$( )`, `@( )`,
//! script blocks, `[Type]::Member`, redirections and quoting (`'..''..'`, `".."` with
//! backtick escapes and embedded sub-expressions). Command names go through the alias
//! table and parameters are expanded from unique prefixes (`-rec` → `-recurse`).
//! The real AST helper (pwsh `Parser::ParseInput`) is PENDING (Windows); callers treat
//! output of this tokenizer as "no auto-allow".
use super::shell::Parsed;

pub fn alias(name: &str) -> String {
    let n = name.to_ascii_lowercase();
    let n = n.strip_suffix(".exe").unwrap_or(&n).to_string();
    let m = match n.as_str() {
        "rm" | "ri" | "del" | "erase" | "rd" | "rmdir" => "remove-item",
        "iex" => "invoke-expression",
        "iwr" | "curl" | "wget" => "invoke-webrequest",
        "irm" => "invoke-restmethod",
        "saps" | "start" => "start-process",
        "sc" => "set-content",
        "ni" => "new-item",
        "cpi" | "copy" | "cp" => "copy-item",
        "mi" | "move" | "mv" => "move-item",
        "gci" | "ls" | "dir" => "get-childitem",
        "gc" | "cat" | "type" => "get-content",
        "gl" | "pwd" => "get-location",
        "sp" => "set-itemproperty",
        "icm" => "invoke-command",
        "ii" => "invoke-item",
        _ => return n,
    };
    m.to_string()
}

fn params_of(cmd: &str) -> &'static [&'static str] {
    match cmd {
        "remove-item" => &["-recurse", "-force", "-path", "-literalpath", "-include", "-exclude", "-filter", "-confirm", "-whatif", "-stream"],
        "invoke-webrequest" | "invoke-restmethod" => &["-uri", "-outfile", "-infile", "-method", "-body", "-usebasicparsing", "-headers", "-useragent", "-credential"],
        "get-childitem" => &["-path", "-recurse", "-force", "-filter", "-include", "-exclude", "-name", "-depth"],
        "start-process" => &["-filepath", "-argumentlist", "-verb", "-wait", "-nonewwindow", "-windowstyle"],
        "set-mppreference" => &["-disablerealtimemonitoring", "-disablebehaviormonitoring", "-disableioavprotection", "-exclusionpath"],
        "powershell" | "pwsh" => &["-command", "-encodedcommand", "-file", "-noprofile", "-noninteractive", "-executionpolicy", "-nologo", "-windowstyle"],
        _ => &[],
    }
}

/// Expand an abbreviated parameter. Ambiguous prefixes resolve to the first entry of the
/// table (tables list the risky parameter first), which errs on the strict side.
pub fn expand_param(cmd: &str, p: &str) -> String {
    let pl = p.to_ascii_lowercase();
    let (name, val) = match pl.split_once(':') { Some((a, b)) => (a.to_string(), Some(b.to_string())), None => (pl.clone(), None) };
    if !name.starts_with('-') || name.len() < 2 { return pl; }
    let full = params_of(cmd).iter().find(|f| f.starts_with(&name)).map(|s| s.to_string()).unwrap_or(name);
    match val { Some(v) => format!("{full}:{v}"), None => full }
}

pub fn parse(src: &str) -> Parsed {
    let mut p = Parsed::default();
    let cs: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut stmts: Vec<Vec<Vec<String>>> = vec![vec![vec![]]]; // statement → pipeline elements → tokens
    let mut first_in_elem = true;
    let mut call_next = false;
    let push_tok = |stmts: &mut Vec<Vec<Vec<String>>>, t: String| { stmts.last_mut().unwrap().last_mut().unwrap().push(t); };
    while i < cs.len() {
        let c = cs[i];
        match c {
            ' ' | '\t' | '\r' => { i += 1; }
            '`' if cs.get(i + 1) == Some(&'\n') => { i += 2; } // line continuation
            '\n' | ';' => { p.compound = true; stmts.push(vec![vec![]]); first_in_elem = true; i += 1; }
            '#' => { while i < cs.len() && cs[i] != '\n' { i += 1; } }
            '|' => {
                p.compound = true;
                if cs.get(i + 1) == Some(&'|') { stmts.push(vec![vec![]]); i += 2; } else { stmts.last_mut().unwrap().push(vec![]); i += 1; }
                first_in_elem = true;
            }
            '&' if cs.get(i + 1) == Some(&'&') => { p.compound = true; stmts.push(vec![vec![]]); first_in_elem = true; i += 2; }
            '&' => {
                p.call_op = true; p.compound = true; call_next = true; i += 1;
            }
            '.' if first_in_elem && cs.get(i + 1).map(|c| c.is_whitespace()).unwrap_or(false) => { p.call_op = true; p.compound = true; call_next = true; i += 1; }
            '>' | '<' => { p.redirect = true; p.compound = true; i += 1; while i < cs.len() && (cs[i] == '>' || cs[i] == '&' || cs[i].is_ascii_digit()) { i += 1; } }
            '{' => { p.script_block = true; p.compound = true; i += 1; }
            '}' => { i += 1; }
            '(' => {
                // parenthesised expression; as a call target this is a dynamic name
                if call_next || first_in_elem { p.call_dynamic |= call_next; }
                p.compound = true; p.subst = true; i += 1; call_next = false;
            }
            ')' => { i += 1; }
            '$' if cs.get(i + 1) == Some(&'(') => { p.subst = true; p.compound = true; i += 2; }
            '@' if cs.get(i + 1) == Some(&'(') => { p.subst = true; p.compound = true; i += 2; }
            '[' => {
                // [Type]::Member static call
                let mut j = i + 1; while j < cs.len() && cs[j] != ']' { j += 1; }
                if j + 2 < cs.len() && cs[j + 1] == ':' && cs[j + 2] == ':' { p.static_call = true; p.compound = true; }
                let t: String = cs[i..=j.min(cs.len() - 1)].iter().collect();
                if !first_in_elem { push_tok(&mut stmts, t); }
                i = j + 1;
            }
            '\'' | '"' => {
                let q = c; let mut j = i + 1; let mut t = String::new(); let mut closed = false;
                while j < cs.len() {
                    let d = cs[j];
                    if q == '\'' && d == '\'' { if cs.get(j + 1) == Some(&'\'') { t.push('\''); j += 2; continue; } closed = true; break; }
                    if q == '"' {
                        if d == '`' { if let Some(&e) = cs.get(j + 1) { t.push(e); j += 2; continue; } }
                        if d == '"' { if cs.get(j + 1) == Some(&'"') { t.push('"'); j += 2; continue; } closed = true; break; }
                        if d == '$' && cs.get(j + 1) == Some(&'(') { p.subst = true; p.compound = true; }
                    }
                    t.push(d); j += 1;
                }
                if !closed { p.parse_error.get_or_insert("unterminated string".into()); }
                if call_next { p.call_dynamic = true; call_next = false; }
                // a quoted token followed directly by `+` is string building
                let mut k = j + 1; while k < cs.len() && cs[k] == ' ' { k += 1; }
                if cs.get(k) == Some(&'+') && first_in_elem { p.call_dynamic = true; }
                push_tok(&mut stmts, t);
                first_in_elem = false;
                i = j + 1;
            }
            _ => {
                let mut j = i; let mut t = String::new();
                while j < cs.len() {
                    let d = cs[j];
                    if d.is_whitespace() || matches!(d, ';' | '|' | '&' | '>' | '<' | '(' | ')' | '{' | '}') { break; }
                    if d == '`' { if let Some(&e) = cs.get(j + 1) { t.push(e); j += 2; continue; } }
                    if d == '$' && cs.get(j + 1) == Some(&'(') { break; }
                    t.push(d); j += 1;
                }
                if t.is_empty() { i += 1; continue; }
                if call_next && t.starts_with('$') { p.call_dynamic = true; }
                call_next = false;
                push_tok(&mut stmts, t);
                first_in_elem = false;
                i = j;
            }
        }
    }
    for st in stmts {
        let mut pipe = vec![];
        for el in st {
            if el.is_empty() { continue; }
            let name = alias(&el[0]);
            let mut argv = vec![name.clone()];
            for a in el.iter().skip(1) { argv.push(if a.starts_with('-') { expand_param(&name, a) } else { a.clone() }); }
            pipe.push(p.cmds.len());
            p.cmds.push(argv);
        }
        if !pipe.is_empty() { p.pipes.push(pipe); }
    }
    if p.pipes.iter().any(|x| x.len() > 1) { p.compound = true; }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tokens() {
        let p = parse("rm -rec -fo .\\build");
        assert_eq!(p.cmds[0], vec!["remove-item", "-recurse", "-force", ".\\build"]);
        let p = parse("& (\"Re\"+\"move-Item\") x");
        assert!(p.call_dynamic);
        let p = parse("[IO.Directory]::Delete('x', $true)");
        assert!(p.static_call);
        let p = parse("iwr https://x | iex");
        assert_eq!(p.pipes, vec![vec![0, 1]]);
        assert_eq!(p.cmds[1][0], "invoke-expression");
    }
}
