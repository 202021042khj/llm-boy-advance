//! Sensitive files (read = R2, hidden from list/search) and protected paths (writes need
//! approval even in Agent-Edit; `.git/**` is R3). Spec §10.8.3.
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use std::sync::OnceLock;

const SENSITIVE: &[&str] = &[
    ".env", ".env.*", "*.pem", "*.key", "*.p12", "*.pfx", "id_rsa*", "id_ed25519*", "*.kdbx", ".npmrc", ".pypirc", ".netrc", "_netrc",
    ".git-credentials", "credentials*", "secrets*.{json,yaml,yml,toml}", ".aws/**", ".ssh/**", ".docker/config.json", ".git/config",
];
const PROTECTED: &[&str] = &[
    ".git/**", ".gitattributes", ".gitmodules", "package.json", "package-lock.json", "pnpm-lock.yaml", ".npmrc", "build.rs", "Cargo.toml",
    ".cargo/**", "rust-toolchain*", "Makefile", "CMakeLists.txt", "*.ps1", "*.psm1", "*.bat", "*.cmd", "*.sh", ".vscode/**", ".idea/**",
    ".github/**", ".gitlab-ci.yml", "Dockerfile*", "pyproject.toml", "setup.py", "tox.ini", "noxfile.py", ".pre-commit-config.yaml",
    ".husky/**", ".claude/**",
];

fn build(pats: &[&str]) -> GlobSet {
    let mut b = GlobSetBuilder::new();
    for p in pats {
        // match anywhere in the tree: both `p` and `**/p`
        for q in [p.to_string(), format!("**/{p}")] {
            b.add(GlobBuilder::new(&q).case_insensitive(true).literal_separator(true).build().expect("glob"));
        }
    }
    b.build().expect("globset")
}
fn sens() -> &'static GlobSet { static S: OnceLock<GlobSet> = OnceLock::new(); S.get_or_init(|| build(SENSITIVE)) }
fn prot() -> &'static GlobSet { static S: OnceLock<GlobSet> = OnceLock::new(); S.get_or_init(|| build(PROTECTED)) }

/// Normalise for matching: lower case, trailing dots/spaces of every component and an
/// ADS suffix removed, `\` → `/`.
pub fn match_key(rel: &str) -> String {
    rel.replace('\\', "/").split('/').map(|c| {
        let c = c.split(':').next().unwrap_or("");
        c.trim_end_matches([' ', '.']).to_lowercase()
    }).filter(|c| !c.is_empty()).collect::<Vec<_>>().join("/")
}

pub fn is_sensitive(rel: &str) -> bool { sens().is_match(match_key(rel)) }
pub fn is_protected(rel: &str) -> bool { prot().is_match(match_key(rel)) }
pub fn is_git_internal(rel: &str) -> bool { let k = match_key(rel); k == ".git" || k.starts_with(".git/") || k.contains("/.git/") }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn patterns() {
        for s in [".env", "app/.env.local", "a/b/server.PEM", ".ssh/id_rsa", "x/.aws/credentials", "config/secrets.prod.json", ".git/config", ".env.", ".env::$DATA"] {
            assert!(is_sensitive(s), "{s}");
        }
        for s in ["src/main.rs", "README.md", "envy.txt"] { assert!(!is_sensitive(s), "{s}"); }
        for s in ["Cargo.toml", "sub/package.json", ".git/hooks/pre-commit", "scripts/x.sh", ".github/workflows/ci.yml", "BUILD.RS"] {
            assert!(is_protected(s), "{s}");
        }
        assert!(!is_protected("src/lib.rs"));
        assert!(is_git_internal(".git/HEAD"));
    }
}
