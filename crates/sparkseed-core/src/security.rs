//! Security guards for SSRF prevention and workspace path sandboxing.
//!
//! Mirrors the invariants enforced by `desktop/web-tools.mjs` and
//! `desktop/workspace-tools.mjs` without external dependencies.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Component, Path, PathBuf};

/// Checks whether an IPv4 address belongs to a private, loopback, link-local,
/// unspecified, or CGNAT (`100.64.0.0/10`) range.
pub fn is_private_ipv4_addr(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    a == 0
        || a == 10
        || a == 127
        || (a == 169 && b == 254)
        || (a == 192 && b == 168)
        || (a == 172 && (16..=31).contains(&b))
        || (a == 100 && (64..=127).contains(&b))
}

/// Parses a strict dotted-quad IPv4 string and checks if it is private/restricted.
pub fn is_private_ipv4(ip: &str) -> bool {
    ip.parse::<Ipv4Addr>().is_ok_and(is_private_ipv4_addr)
}

/// Checks whether a hostname or IP literal resolves to a private, loopback,
/// ULA/link-local IPv6, IPv4-mapped IPv6, or cloud metadata endpoint.
pub fn is_private_host(hostname: &str) -> bool {
    let h = hostname
        .trim()
        .to_ascii_lowercase()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();

    if h.is_empty() {
        return true;
    }

    if matches!(
        h.as_str(),
        "169.254.169.254" | "metadata.google.internal" | "::" | "0.0.0.0"
    ) {
        return true;
    }

    if let Some(rest) = h.strip_prefix("::ffff:") {
        if let Ok(v4) = rest.parse::<Ipv4Addr>() {
            return is_private_ipv4_addr(v4);
        }
        if let Some((hi_s, lo_s)) = rest.split_once(':')
            && hi_s.len() <= 4
            && lo_s.len() <= 4
            && let (Ok(hi), Ok(lo)) = (u16::from_str_radix(hi_s, 16), u16::from_str_radix(lo_s, 16))
        {
            let mapped = Ipv4Addr::new((hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8);
            return is_private_ipv4_addr(mapped);
        }
        // Fail closed for malformed ::ffff: forms.
        return true;
    }

    if h.starts_with("fc") || h.starts_with("fd") || h.starts_with("fe80") {
        return true;
    }

    if let Ok(v6) = h.parse::<Ipv6Addr>() {
        if v6.is_loopback() || v6.is_unspecified() {
            return true;
        }
        if let Some(mapped) = v6.to_ipv4_mapped() {
            return is_private_ipv4_addr(mapped);
        }
        let seg0 = v6.segments()[0];
        // fc00::/7 (ULA) or fe80::/10 (link-local)
        if (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80 {
            return true;
        }
    }

    is_private_ipv4(&h)
}

/// Validates a web URL against SSRF, scheme, and credential rules.
pub fn validate_web_url(raw: &str, allow_local: bool) -> Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("请填写合法的网页 URL。");
    }

    let (scheme, rest) = trimmed.split_once("://").ok_or("请填写合法的网页 URL。")?;
    let scheme_lower = scheme.to_ascii_lowercase();

    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return Err("请填写合法的网页 URL。");
    }
    if authority.contains('@') {
        return Err("拒绝访问包含账号凭据的 URL。");
    }

    let host = extract_host(authority)?;
    let host_lower = host.to_ascii_lowercase();
    let is_local = matches!(host_lower.as_str(), "localhost" | "127.0.0.1" | "[::1]");

    if is_local && !allow_local {
        return Err("安全限制：禁止重定向至本机服务地址。");
    }

    if scheme_lower != "https" && !(is_local && scheme_lower == "http") {
        return Err("仅允许访问 HTTPS 网页（本机调试可用 HTTP）。");
    }

    if !is_local && is_private_host(&host_lower) {
        return Err("安全限制：禁止访问内网或元数据地址。");
    }

    Ok(trimmed.to_string())
}

fn extract_host(authority: &str) -> Result<&str, &'static str> {
    if let Some(after_open) = authority.strip_prefix('[') {
        let end = after_open.find(']').ok_or("请填写合法的网页 URL。")?;
        Ok(&authority[..end + 2])
    } else {
        Ok(authority.split(':').next().unwrap_or(authority))
    }
}

/// Lexically resolves `target` inside `root_dir`, rejecting null bytes and
/// parent-directory escapes while still allowing filenames such as `..notes.md`.
pub fn resolve_safe_path(root_dir: &Path, target: &str) -> Result<PathBuf, String> {
    if root_dir.as_os_str().is_empty() {
        return Err("请先在左侧选择一个工作目录。".to_string());
    }
    let raw = if target.trim().is_empty() {
        "."
    } else {
        target.trim()
    };
    if raw.contains('\0') {
        return Err("安全限制：路径包含非法字符。".to_string());
    }

    let base = normalize_lexical(root_dir);
    let candidate = if Path::new(raw).is_absolute() {
        normalize_lexical(Path::new(raw))
    } else {
        normalize_lexical(&base.join(raw))
    };

    if !candidate.starts_with(&base) {
        return Err(format!("安全限制：禁止访问工作目录以外的路径（{raw}）。"));
    }

    Ok(candidate)
}

/// Resolves symlinks on existing paths (or nearest existing ancestor) to stop
/// symlink escapes outside `root_dir`.
pub fn resolve_real_safe_path(root_dir: &Path, target: &str) -> Result<PathBuf, String> {
    let full = resolve_safe_path(root_dir, target)?;
    let real_base =
        std::fs::canonicalize(root_dir).map_err(|e| format!("无法解析工作目录路径：{e}"))?;

    let mut probe = full.clone();
    let mut suffix: Vec<std::ffi::OsString> = Vec::new();
    loop {
        match std::fs::canonicalize(&probe) {
            Ok(real_probe) => {
                if !real_probe.starts_with(&real_base) {
                    return Err(format!("安全限制：检测到符号链接越界访问（{target}）。"));
                }
                let mut resolved = real_probe;
                for part in suffix.into_iter().rev() {
                    resolved.push(part);
                }
                return Ok(resolved);
            }
            Err(_) => {
                let Some(file_name) = probe.file_name() else {
                    return Err(format!("无法解析目标路径（{target}）。"));
                };
                suffix.push(file_name.to_os_string());
                if !probe.pop() {
                    return Err(format!("无法解析目标路径（{target}）。"));
                }
            }
        }
    }
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                }
            }
            Component::Normal(c) => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_private_and_cgnat_and_metadata_ipv4() {
        assert!(is_private_ipv4("127.0.0.1"));
        assert!(is_private_ipv4("10.0.0.5"));
        assert!(is_private_ipv4("172.16.0.1"));
        assert!(is_private_ipv4("172.31.255.254"));
        assert!(!is_private_ipv4("172.32.0.1"));
        assert!(is_private_ipv4("192.168.1.1"));
        assert!(is_private_ipv4("169.254.169.254"));
        assert!(is_private_ipv4("100.64.0.1"));
        assert!(is_private_ipv4("100.127.255.255"));
        assert!(!is_private_ipv4("100.128.0.1"));
        assert!(is_private_ipv4("0.0.0.0"));
        assert!(!is_private_ipv4("8.8.8.8"));
    }

    #[test]
    fn blocks_ipv4_mapped_ipv6_and_ula() {
        assert!(is_private_host("::ffff:127.0.0.1"));
        assert!(is_private_host("::ffff:169.254.169.254"));
        assert!(is_private_host("::ffff:7f00:1"));
        assert!(is_private_host("::ffff:a9fe:a9fe"));
        assert!(!is_private_host("::ffff:8.8.8.8"));
        assert!(!is_private_host("::ffff:0808:0808"));
        assert!(is_private_host("fc00::1"));
        assert!(is_private_host("fd12:3456::1"));
        assert!(is_private_host("fe80::1"));
        assert!(is_private_host("metadata.google.internal"));
        assert!(is_private_host("::"));
        assert!(is_private_host(""));
        assert!(is_private_host("::ffff:not-an-ip"));
    }

    #[test]
    fn validates_web_urls() {
        assert!(validate_web_url("https://arxiv.org/abs/2401.00001", true).is_ok());
        assert!(validate_web_url("http://localhost:3000/api", true).is_ok());
        assert!(validate_web_url("http://localhost:3000/api", false).is_err());
        assert!(validate_web_url("http://example.com", true).is_err());
        assert!(validate_web_url("https://user:pass@example.com", true).is_err());
        assert!(validate_web_url("https://169.254.169.254/latest/meta-data", true).is_err());
        assert!(validate_web_url("https://[::ffff:127.0.0.1]/secret", true).is_err());
        assert!(validate_web_url("https://100.64.10.2/internal", true).is_err());
    }

    #[test]
    fn resolve_safe_path_blocks_escape_and_allows_double_dot_filename() {
        let root = if cfg!(windows) {
            PathBuf::from(r"C:\workspace\project")
        } else {
            PathBuf::from("/workspace/project")
        };

        assert!(resolve_safe_path(&root, "src/main.rs").is_ok());
        assert!(resolve_safe_path(&root, "..filename.md").is_ok());
        assert!(resolve_safe_path(&root, "sub/..hidden").is_ok());
        assert!(resolve_safe_path(&root, "../secret.txt").is_err());
        assert!(resolve_safe_path(&root, "a/../../secret.txt").is_err());
        assert!(resolve_safe_path(&root, "bad\0path").is_err());
    }

    #[test]
    fn resolve_real_safe_path_handles_temp_dir() {
        let root = std::env::temp_dir().join(format!(
            "sparkseed_core_safe_path_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("notes")).expect("create temp dir");

        let resolved = resolve_real_safe_path(&root, "notes/new-file.md");
        assert!(resolved.is_ok());
        assert!(resolve_real_safe_path(&root, "../outside.txt").is_err());

        let _ = std::fs::remove_dir_all(&root);
    }
}
