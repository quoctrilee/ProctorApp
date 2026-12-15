// URL whitelist matcher with wildcard support and loopback handling
use url::Url;

#[derive(Debug, Clone, Default)]
pub struct OriginMatcher {
    allowed_patterns: Vec<String>,
    allow_loopback: bool,
}

impl OriginMatcher {
    pub fn new(allowed_patterns: Vec<String>, allow_loopback: bool) -> Self {
        Self {
            allowed_patterns,
            allow_loopback,
        }
    }

    /// Check if a given URL is allowed by the whitelist policy.
    pub fn is_allowed(&self, url_str: &str) -> bool {
        let parsed = match Url::parse(url_str) {
            Ok(u) => u,
            Err(_) => return false,
        };

        if !matches!(parsed.scheme(), "http" | "https") {
            return false;
        }

        // If loopback is allowed (e.g. dev mode or configured for testing)
        if self.allow_loopback {
            if let Some(host) = parsed.host_str() {
                if host == "localhost" || host == "127.0.0.1" || host == "::1" {
                    return true;
                }
            }
        }

        // If pattern list is empty and not loopback, deny by default
        if self.allowed_patterns.is_empty() {
            return false;
        }

        let host = match parsed.host_str() {
            Some(h) => h.to_lowercase(),
            None => return false,
        };

        let scheme = parsed.scheme().to_lowercase();
        let port = parsed.port();
        let path = parsed.path();

        for pattern in &self.allowed_patterns {
            if pattern == "*" || pattern == "*://*" {
                return true;
            }

            // Pattern can be a full URL, or a domain with wildcard like *.domain.com
            if let Ok(pattern_url) = Url::parse(pattern) {
                if pattern_url.scheme().to_lowercase() != scheme {
                    continue;
                }

                if let Some(pattern_host) = pattern_url.host_str() {
                    let pattern_host = pattern_host.to_lowercase();
                    if !match_host(&host, &pattern_host) {
                        continue;
                    }
                }

                if pattern_url.port().is_some() && pattern_url.port() != port {
                    continue;
                }

                let pattern_path = pattern_url.path();
                if pattern_path != "/" && !pattern_path.is_empty() {
                    if !match_path(path, pattern_path) {
                        continue;
                    }
                }

                return true;
            } else {
                // Raw domain or wildcard pattern like "*.vku.udn.vn"
                let clean_pattern = pattern
                    .trim_start_matches("https://")
                    .trim_start_matches("http://");

                let (p_host, p_path) = match clean_pattern.find('/') {
                    Some(idx) => (&clean_pattern[..idx], &clean_pattern[idx..]),
                    None => (clean_pattern, ""),
                };

                if match_host(&host, &p_host.to_lowercase()) {
                    if p_path.is_empty() || p_path == "/" || match_path(path, p_path) {
                        return true;
                    }
                }
            }
        }

        false
    }
}

fn match_host(host: &str, pattern_host: &str) -> bool {
    if host == pattern_host {
        return true;
    }

    if let Some(suffix) = pattern_host.strip_prefix("*.") {
        if host.ends_with(suffix) {
            let prefix_len = host.len() - suffix.len();
            if prefix_len > 0 && host.as_bytes()[prefix_len - 1] == b'.' {
                return true;
            }
        }
    }

    false
}

fn match_path(path: &str, pattern_path: &str) -> bool {
    if let Some(prefix) = pattern_path.strip_suffix('*') {
        path.starts_with(prefix)
    } else {
        path == pattern_path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_exact_match() {
        let matcher = OriginMatcher::new(vec!["https://exam.vku.udn.vn".into()], false);
        assert!(matcher.is_allowed("https://exam.vku.udn.vn/"));
        assert!(matcher.is_allowed("https://exam.vku.udn.vn/test/quiz"));
        assert!(!matcher.is_allowed("http://exam.vku.udn.vn/"));
        assert!(!matcher.is_allowed("https://other.vku.udn.vn/"));
    }

    #[test]
    fn test_wildcard_domain() {
        let matcher = OriginMatcher::new(vec!["*.vku.udn.vn".into()], false);
        assert!(matcher.is_allowed("https://exam.vku.udn.vn/"));
        assert!(matcher.is_allowed("https://lms.vku.udn.vn/course/1"));
        assert!(!matcher.is_allowed("https://vku.udn.com/"));
    }

    #[test]
    fn test_loopback_allowed() {
        let matcher = OriginMatcher::new(vec![], true);
        assert!(matcher.is_allowed("http://localhost:8787/test"));
        assert!(matcher.is_allowed("http://127.0.0.1:3000/"));
        assert!(!matcher.is_allowed("https://google.com"));
    }

    #[test]
    fn wildcard_cannot_allow_non_web_protocols() {
        let matcher = OriginMatcher::new(vec!["*".into()], true);
        assert!(!matcher.is_allowed("file:///C:/Windows/win.ini"));
        assert!(!matcher.is_allowed("proctor://join/EXAM"));
        assert!(matcher.is_allowed("https://exam.vku.udn.vn/"));
    }

    #[test]
    fn test_path_pattern() {
        let matcher = OriginMatcher::new(vec!["https://example.com/exam/*".into()], false);
        assert!(matcher.is_allowed("https://example.com/exam/take"));
        assert!(!matcher.is_allowed("https://example.com/other"));
    }
}
