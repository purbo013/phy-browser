use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use url::Url;

const MAX_PENDING: usize = 50;
const MAX_LIST_SIZE: usize = 10_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockEntry {
    pub url: String,
    #[serde(default = "default_mode_full")]
    pub mode: String, // "domain" | "full"
    #[serde(default)]
    pub hits: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhitelistEntry {
    pub url: String,
    #[serde(default)]
    pub hits: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeywordEntry {
    pub keyword: String,
    #[serde(default)]
    pub hits: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingEntry {
    pub url: String,
    pub timestamp: i64,
    #[serde(default)]
    pub hits: u64,
}

fn default_mode_full() -> String {
    "full".to_string()
}
fn default_mode_domain() -> String {
    "domain".to_string()
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockerConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_mode_domain")]
    pub default_mode: String, // "domain" | "full"
    #[serde(default)]
    pub blocked: Vec<BlockEntry>,
    #[serde(default)]
    pub whitelist: Vec<WhitelistEntry>,
    #[serde(default)]
    pub keywords: Vec<KeywordEntry>,
    #[serde(default)]
    pub pending: Vec<PendingEntry>,
}

impl Default for BlockerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            default_mode: "domain".to_string(),
            blocked: Vec::new(),
            whitelist: Vec::new(),
            keywords: Vec::new(),
            pending: Vec::new(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum BlockDecision {
    Allow,
    Blocked(String),
    Pending,
}

pub fn is_system_url(url: &str) -> bool {
    let s = url.trim();
    s.is_empty()
        || s.starts_with("phy://")
        || s.starts_with("about:")
        || s.starts_with("chrome://")
        || s.starts_with("edge://")
        || s.starts_with("devtools://")
        || s.starts_with("file://")
        || s.starts_with("data:")
}

pub fn normalize_url(raw: &str) -> String {
    let trimmed = raw.trim();
    let candidate = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    if let Ok(mut parsed) = Url::parse(&candidate) {
        if let Some(host) = parsed.host_str() {
            let lower = host.to_ascii_lowercase();
            let _ = parsed.set_host(Some(&lower));
        }
        let origin = parsed.origin().ascii_serialization();
        let path = parsed.path();
        let query = parsed
            .query()
            .map(|q| format!("?{q}"))
            .unwrap_or_default();
        let mut norm = format!("{origin}{path}{query}");
        if norm.ends_with('/') && path != "/" {
            norm.pop();
        }
        norm
    } else {
        trimmed.to_ascii_lowercase().trim_end_matches('/').to_string()
    }
}

pub fn to_domain_url(raw: &str) -> String {
    let trimmed = raw.trim();
    let candidate = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    if let Ok(mut parsed) = Url::parse(&candidate) {
        if let Some(host) = parsed.host_str() {
            let lower = host.to_ascii_lowercase();
            let _ = parsed.set_host(Some(&lower));
        }
        parsed.origin().ascii_serialization()
    } else {
        trimmed.to_ascii_lowercase()
    }
}

pub fn normalize_keyword(kw: &str) -> String {
    kw.trim().to_ascii_lowercase()
}

pub fn extract_host(raw: &str) -> String {
    let trimmed = raw.trim();
    let candidate = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    if let Ok(parsed) = Url::parse(&candidate) {
        if let Some(host) = parsed.host_str() {
            return host.to_ascii_lowercase();
        }
    }
    trimmed
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn lookup_host_idx(map: &HashMap<String, usize>, host: &str) -> Option<usize> {
    if host.is_empty() {
        return None;
    }
    if let Some(&idx) = map.get(host) {
        return Some(idx);
    }
    let bare = host.strip_prefix("www.").unwrap_or(host);
    if bare != host {
        if let Some(&idx) = map.get(bare) {
            return Some(idx);
        }
    }
    let mut rest = bare;
    while let Some(pos) = rest.find('.') {
        let parent = &rest[pos + 1..];
        if !parent.contains('.') {
            break;
        }
        if let Some(&idx) = map.get(parent) {
            return Some(idx);
        }
        rest = parent;
    }
    None
}

pub struct BlockerEngine {
    pub config: BlockerConfig,
    domain_idx: HashMap<String, usize>,
    domain_host_idx: HashMap<String, usize>,
    full_idx: HashMap<String, usize>,
    whitelist_idx: HashMap<String, usize>,
    whitelist_host_idx: HashMap<String, usize>,
    pub dirty: bool,
}

impl BlockerEngine {
    pub fn from_config(config: BlockerConfig) -> Self {
        let mut engine = Self {
            config,
            domain_idx: HashMap::new(),
            domain_host_idx: HashMap::new(),
            full_idx: HashMap::new(),
            whitelist_idx: HashMap::new(),
            whitelist_host_idx: HashMap::new(),
            dirty: false,
        };
        engine.rebuild_indexes();
        engine
    }

    pub fn rebuild_indexes(&mut self) {
        self.domain_idx.clear();
        self.domain_host_idx.clear();
        self.full_idx.clear();
        self.whitelist_idx.clear();
        self.whitelist_host_idx.clear();
        for (i, b) in self.config.blocked.iter().enumerate() {
            if b.mode == "domain" {
                self.domain_idx.entry(b.url.clone()).or_insert(i);
                let host = extract_host(&b.url);
                if !host.is_empty() {
                    self.domain_host_idx.entry(host.clone()).or_insert(i);
                    if let Some(bare) = host.strip_prefix("www.") {
                        self.domain_host_idx.entry(bare.to_string()).or_insert(i);
                    }
                }
            } else {
                self.full_idx.entry(b.url.clone()).or_insert(i);
            }
        }
        for (i, w) in self.config.whitelist.iter().enumerate() {
            self.whitelist_idx.entry(w.url.clone()).or_insert(i);
            let host = extract_host(&w.url);
            if !host.is_empty() {
                self.whitelist_host_idx.entry(host.clone()).or_insert(i);
                if let Some(bare) = host.strip_prefix("www.") {
                    self.whitelist_host_idx.entry(bare.to_string()).or_insert(i);
                }
            }
        }
    }

    pub fn load(base_dir: &Path) -> Self {
        let path = base_dir.join("blocker.json");
        let config = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<BlockerConfig>(&raw).ok())
            .unwrap_or_default();
        Self::from_config(config)
    }

    pub fn save(&mut self, base_dir: &Path) {
        let path = base_dir.join("blocker.json");
        if let Ok(json) = serde_json::to_string(&self.config) {
            let tmp = path.with_extension("tmp");
            if fs::write(&tmp, &json).is_ok() {
                if fs::rename(&tmp, &path).is_err() {
                    let _ = fs::write(&path, &json);
                    let _ = fs::remove_file(&tmp);
                }
                self.dirty = false;
            }
        }
    }

    pub fn save_if_dirty(&mut self, base_dir: &Path) {
        if self.dirty {
            self.save(base_dir);
        }
    }

    fn eval_rules(
        &mut self,
        normalized: &str,
        domain: &str,
        host: &str,
    ) -> Option<BlockDecision> {
        let haystack = normalized.to_ascii_lowercase();

        // 2. Keyword blocks (override whitelist)
        let mut kw_hit: Option<String> = None;
        for kw in &mut self.config.keywords {
            if !kw.keyword.is_empty() && haystack.contains(&kw.keyword) {
                kw.hits += 1;
                if kw_hit.is_none() {
                    kw_hit = Some(kw.keyword.clone());
                }
            }
        }
        if let Some(k) = kw_hit {
            self.dirty = true;
            return Some(BlockDecision::Blocked(format!("Kata kunci: {k}")));
        }

        // 3. Whitelist domain (O(1) HashMap lookup + subdomain/www match)
        if let Some(idx) = self
            .whitelist_idx
            .get(domain)
            .copied()
            .or_else(|| lookup_host_idx(&self.whitelist_host_idx, host))
        {
            if let Some(wl) = self.config.whitelist.get_mut(idx) {
                wl.hits += 1;
                self.dirty = true;
                return Some(BlockDecision::Allow);
            }
        }

        // 4. Domain block (with www/subdomain match) / Full URL block
        if let Some(idx) = self
            .domain_idx
            .get(domain)
            .copied()
            .or_else(|| lookup_host_idx(&self.domain_host_idx, host))
        {
            if let Some(entry) = self.config.blocked.get_mut(idx) {
                entry.hits += 1;
                self.dirty = true;
                return Some(BlockDecision::Blocked(format!("Domain: {}", entry.url)));
            }
        }
        if let Some(&idx) = self.full_idx.get(normalized) {
            if let Some(entry) = self.config.blocked.get_mut(idx) {
                entry.hits += 1;
                self.dirty = true;
                return Some(BlockDecision::Blocked(format!("URL: {}", entry.url)));
            }
        }

        None
    }

    /// Checks only active block/whitelist rules without recording unmatched URLs to Pending.
    /// Ideal for NavigationStarting interception before a page loads.
    pub fn check_blocked_only(&mut self, raw_url: &str) -> BlockDecision {
        if !self.config.enabled || is_system_url(raw_url) {
            return BlockDecision::Allow;
        }
        let normalized = normalize_url(raw_url);
        let domain = to_domain_url(raw_url);
        let host = extract_host(raw_url);
        self.eval_rules(&normalized, &domain, &host)
            .unwrap_or(BlockDecision::Allow)
    }

    /// Evaluates a URL using the exact Tab Blocker priority order:
    /// 1. System URLs -> Allow
    /// 2. Keyword match -> Blocked (overrides whitelist!)
    /// 3. Whitelist domain -> Allow
    /// 4. Domain or Full URL block -> Blocked
    /// 5. Otherwise -> record in Pending (if not already there)
    pub fn check_url(&mut self, raw_url: &str) -> BlockDecision {
        if !self.config.enabled || is_system_url(raw_url) {
            return BlockDecision::Allow;
        }

        let normalized = normalize_url(raw_url);
        let domain = to_domain_url(raw_url);
        let host = extract_host(raw_url);

        if let Some(decision) = self.eval_rules(&normalized, &domain, &host) {
            return decision;
        }

        // 5. Record in Pending ("Tab Baru Terdeteksi")
        let now = Utc::now().timestamp_millis();
        if let Some(pos) = self.config.pending.iter().position(|p| p.url == normalized) {
            let mut item = self.config.pending.remove(pos);
            item.hits += 1;
            item.timestamp = now;
            self.config.pending.insert(0, item);
        } else {
            self.config.pending.insert(
                0,
                PendingEntry {
                    url: normalized,
                    timestamp: now,
                    hits: 1,
                },
            );
            if self.config.pending.len() > MAX_PENDING {
                self.config.pending.truncate(MAX_PENDING);
            }
        }

        self.dirty = true;
        BlockDecision::Pending
    }

    pub fn add_block(&mut self, raw_url: &str, mode: &str) -> bool {
        if is_system_url(raw_url) {
            return false;
        }
        let target = if mode == "domain" {
            to_domain_url(raw_url)
        } else {
            normalize_url(raw_url)
        };
        let norm_mode = if mode == "domain" { "domain" } else { "full" };

        // Remove from whitelist if blocking domain
        if norm_mode == "domain" {
            self.config.whitelist.retain(|w| w.url != target);
        }
        // Remove matching items from pending
        self.config.pending.retain(|p| {
            if norm_mode == "domain" {
                to_domain_url(&p.url) != target
            } else {
                p.url != target
            }
        });

        let already_exists = if norm_mode == "domain" {
            self.domain_idx.contains_key(&target)
        } else {
            self.full_idx.contains_key(&target)
        };
        if already_exists {
            return false;
        }
        if self.config.blocked.len() >= MAX_LIST_SIZE {
            self.config.blocked.pop();
        }
        self.config.blocked.insert(
            0,
            BlockEntry {
                url: target,
                mode: norm_mode.to_string(),
                hits: 0,
            },
        );
        self.rebuild_indexes();
        self.dirty = true;
        true
    }

    pub fn add_whitelist(&mut self, raw_url: &str) -> bool {
        if is_system_url(raw_url) {
            return false;
        }
        let domain = to_domain_url(raw_url);
        // Remove domain block & pending items for this domain
        self.config
            .blocked
            .retain(|b| !(b.mode == "domain" && b.url == domain));
        self.config
            .pending
            .retain(|p| to_domain_url(&p.url) != domain);

        if self.whitelist_idx.contains_key(&domain) {
            return false;
        }
        if self.config.whitelist.len() >= MAX_LIST_SIZE {
            self.config.whitelist.pop();
        }
        self.config.whitelist.insert(
            0,
            WhitelistEntry {
                url: domain,
                hits: 0,
            },
        );
        self.rebuild_indexes();
        self.dirty = true;
        true
    }

    pub fn add_keyword(&mut self, raw_kw: &str) -> bool {
        let kw = normalize_keyword(raw_kw);
        if kw.is_empty() || self.config.keywords.iter().any(|k| k.keyword == kw) {
            return false;
        }
        if self.config.keywords.len() >= MAX_LIST_SIZE {
            self.config.keywords.pop();
        }
        self.config
            .keywords
            .insert(0, KeywordEntry { keyword: kw, hits: 0 });
        self.dirty = true;
        true
    }

    pub fn remove_entry(&mut self, list_type: &str, value: &str, mode: Option<&str>) {
        match list_type {
            "blocked" => {
                let m = mode.unwrap_or("full");
                self.config
                    .blocked
                    .retain(|b| !(b.url == value && b.mode == m));
                self.rebuild_indexes();
            }
            "whitelist" => {
                self.config.whitelist.retain(|w| w.url != value);
                self.rebuild_indexes();
            }
            "keyword" => {
                self.config.keywords.retain(|k| k.keyword != value);
            }
            _ => {}
        }
        self.dirty = true;
    }

    pub fn dismiss_pending(&mut self, url: &str) {
        self.config.pending.retain(|p| p.url != url);
        self.dirty = true;
    }

    pub fn clear_pending(&mut self) {
        self.config.pending.clear();
        self.dirty = true;
    }

    pub fn sanitize_pending(&mut self) {
        let wl: HashSet<String> = self.config.whitelist.iter().map(|w| w.url.clone()).collect();
        self.config
            .pending
            .retain(|p| !wl.contains(&to_domain_url(&p.url)));
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_blocker_priority_rules() {
        let mut engine = BlockerEngine::from_config(BlockerConfig::default());
        assert_eq!(engine.check_url("phy://newtab"), BlockDecision::Allow);

        // Whitelist youtube.com, but block keyword "shorts"
        assert!(engine.add_whitelist("https://www.youtube.com/watch?v=123"));
        assert!(engine.add_keyword("shorts"));

        assert_eq!(
            engine.check_url("https://www.youtube.com/watch?v=123"),
            BlockDecision::Allow
        );
        assert!(matches!(
            engine.check_url("https://www.youtube.com/shorts/abc"),
            BlockDecision::Blocked(_)
        ));

        // Domain block
        assert!(engine.add_block("https://facebook.com/feed", "domain"));
        assert!(matches!(
            engine.check_url("https://facebook.com/profile"),
            BlockDecision::Blocked(_)
        ));

        // Unmatched URL goes to pending
        assert_eq!(
            engine.check_url("https://example.com/docs/"),
            BlockDecision::Pending
        );
        assert_eq!(engine.config.pending.len(), 1);
        assert_eq!(engine.config.pending[0].url, "https://example.com/docs");
    }

    #[test]
    fn test_o1_index_and_dirty_flag() {
        let mut engine = BlockerEngine::from_config(BlockerConfig::default());
        assert!(!engine.dirty);

        // Add 2000 domain rules (> old 1000 cap) and verify O(1) lookup + removal
        for i in 0..2000 {
            assert!(engine.add_block(&format!("https://spam{i}.example.net"), "domain"));
        }
        assert!(engine.dirty);
        assert_eq!(engine.config.blocked.len(), 2000);
        assert!(matches!(
            engine.check_url("https://spam1999.example.net/promo"),
            BlockDecision::Blocked(_)
        ));
        assert!(matches!(
            engine.check_url("https://spam0.example.net/promo"),
            BlockDecision::Blocked(_)
        ));

        // Remove entry and verify index stays consistent
        engine.remove_entry("blocked", "https://spam0.example.net", Some("domain"));
        assert_eq!(
            engine.check_url("https://spam0.example.net/promo"),
            BlockDecision::Pending
        );
        assert!(matches!(
            engine.check_url("https://spam1999.example.net/promo"),
            BlockDecision::Blocked(_)
        ));
    }

    #[test]
    fn test_subdomain_and_www_blocking() {
        let mut engine = BlockerEngine::from_config(BlockerConfig::default());

        assert!(engine.add_block("https://www.meta.ai/c/123", "domain"));
        assert!(matches!(
            engine.check_blocked_only("https://meta.ai/"),
            BlockDecision::Blocked(_)
        ));
        assert!(matches!(
            engine.check_blocked_only("https://chat.meta.ai/login"),
            BlockDecision::Blocked(_)
        ));
        assert!(matches!(
            engine.check_blocked_only("http://www.meta.ai/"),
            BlockDecision::Blocked(_)
        ));

        // check_blocked_only should NOT add unmatched URLs to pending
        assert_eq!(
            engine.check_blocked_only("https://allowed-site.org/page"),
            BlockDecision::Allow
        );
        assert!(engine.config.pending.is_empty());
    }
}
