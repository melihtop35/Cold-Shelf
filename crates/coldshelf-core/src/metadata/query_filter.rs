//! Search query filter parser (`#year:`, `#tag:`, `#provider:`, `#dev:`, `#pub:`, `#id:`)
//! and candidate matcher for interactive Fix Match search.

use super::types::fold_unicode_to_ascii;
use crate::model::MetadataSearchCandidate;

/// Supported year filter predicates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YearCondition {
    Exact(u32),
    Range(u32, u32),
    Gte(u32),
    Gt(u32),
    Lte(u32),
    Lt(u32),
}

impl YearCondition {
    pub fn matches(&self, year: u32) -> bool {
        match *self {
            Self::Exact(y) => year == y,
            Self::Range(start, end) => year >= start && year <= end,
            Self::Gte(y) => year >= y,
            Self::Gt(y) => year > y,
            Self::Lte(y) => year <= y,
            Self::Lt(y) => year < y,
        }
    }
}

/// Bitmask-style struct controlling which external providers are queried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderMask {
    pub steam: bool,
    pub epic: bool,
    pub gog: bool,
    pub lutris: bool,
    pub pcgamingwiki: bool,
    pub microsoft_store: bool,
}

impl ProviderMask {
    pub const fn all() -> Self {
        Self {
            steam: true,
            epic: true,
            gog: true,
            lutris: true,
            pcgamingwiki: true,
            microsoft_store: true,
        }
    }

    pub const fn none() -> Self {
        Self {
            steam: false,
            epic: false,
            gog: false,
            lutris: false,
            pcgamingwiki: false,
            microsoft_store: false,
        }
    }

    pub const fn is_all(&self) -> bool {
        self.steam
            && self.epic
            && self.gog
            && self.lutris
            && self.pcgamingwiki
            && self.microsoft_store
    }

    pub const fn any(&self) -> bool {
        self.steam
            || self.epic
            || self.gog
            || self.lutris
            || self.pcgamingwiki
            || self.microsoft_store
    }
}

/// Structured filter clauses extracted from a search query string.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchQueryFilters {
    pub years: Vec<YearCondition>,
    pub tag_groups: Vec<Vec<String>>,
    pub providers: Vec<String>,
    pub developers: Vec<Vec<String>>,
    pub publishers: Vec<Vec<String>>,
    pub ids: Vec<String>,
}

/// Result of splitting a search string into plain text and `#key:value` filter clauses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedSearchQuery {
    pub text_query: String,
    pub filters: SearchQueryFilters,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FilterKey {
    Year,
    Tag,
    Provider,
    Dev,
    Pub,
    Id,
}

fn classify_filter_key(raw_key: &str) -> Option<FilterKey> {
    let folded = fold_unicode_to_ascii(raw_key).to_ascii_lowercase();
    match folded.as_str() {
        "year" | "y" | "yil" => Some(FilterKey::Year),
        "tag" | "genre" | "tur" => Some(FilterKey::Tag),
        "provider" | "source" | "kaynak" | "store" | "magaza" => Some(FilterKey::Provider),
        "dev" | "developer" | "gelistirici" => Some(FilterKey::Dev),
        "pub" | "publisher" | "yayinci" => Some(FilterKey::Pub),
        "id" => Some(FilterKey::Id),
        _ => None,
    }
}

fn canonicalize_provider(raw: &str) -> String {
    let folded = fold_unicode_to_ascii(raw).trim().to_ascii_lowercase();
    match folded.as_str() {
        "steam" => "steam".to_owned(),
        "gog" | "gog_product" | "gog.com" => "gog".to_owned(),
        "epic" | "epic_graphql" | "epicgames" | "egs" => "epic_graphql".to_owned(),
        "xbox" | "ms" | "microsoft" | "microsoft_store" | "msstore" | "gamepass" => {
            "microsoft_store".to_owned()
        }
        "lutris" => "lutris".to_owned(),
        "pcgw" | "pcgamingwiki" => "pcgamingwiki".to_owned(),
        "wiki" | "wikipedia" => "wikipedia".to_owned(),
        other => other.to_owned(),
    }
}

fn parse_year_clause(raw: &str) -> Option<YearCondition> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix(">=") {
        return rest.trim().parse::<u32>().ok().map(YearCondition::Gte);
    }
    if let Some(rest) = s.strip_prefix("<=") {
        return rest.trim().parse::<u32>().ok().map(YearCondition::Lte);
    }
    if let Some(rest) = s.strip_prefix('>') {
        return rest.trim().parse::<u32>().ok().map(YearCondition::Gt);
    }
    if let Some(rest) = s.strip_prefix('<') {
        return rest.trim().parse::<u32>().ok().map(YearCondition::Lt);
    }

    if let Some((a, b)) = s.split_once("..").or_else(|| s.split_once('-')) {
        if let (Ok(y1), Ok(y2)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) {
            let (lo, hi) = if y1 <= y2 { (y1, y2) } else { (y2, y1) };
            return Some(YearCondition::Range(lo, hi));
        }
    }

    // Decade shorthands: "2000s" -> 2000..=2009, "200x" -> 2000..=2009, "199x" -> 1990..=1999
    if let Some(prefix) = s.strip_suffix('s') {
        if prefix.len() == 4 && prefix.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(base) = prefix.parse::<u32>() {
                return Some(YearCondition::Range(base, base + 9));
            }
        }
    }
    if let Some(prefix) = s.strip_suffix('x') {
        if prefix.len() == 3 && prefix.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(base) = prefix.parse::<u32>() {
                let start = base * 10;
                return Some(YearCondition::Range(start, start + 9));
            }
        }
    }

    // 3-digit prefix (e.g. "199" -> 1990..=1999)
    if s.len() == 3 && s.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(base) = s.parse::<u32>() {
            let start = base * 10;
            return Some(YearCondition::Range(start, start + 9));
        }
    }

    if s.len() == 4 && s.chars().all(|c| c.is_ascii_digit()) {
        return s.parse::<u32>().ok().map(YearCondition::Exact);
    }

    None
}

fn parse_comma_terms(raw_val: &str) -> Vec<String> {
    raw_val
        .split(',')
        .map(|part| fold_unicode_to_ascii(part).trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Scans a raw query string into whitespace-delimited tokens while keeping quoted segments
/// attached to `#key:"value with spaces"` intact.
fn tokenize_preserving_quotes(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;

    for ch in raw.chars() {
        if let Some(q) = quote {
            current.push(ch);
            if ch == q {
                quote = None;
            }
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else {
            if (ch == '"' || ch == '\'') && current.starts_with('#') && current.contains(':') {
                quote = Some(ch);
            }
            current.push(ch);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn unquote_value(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 {
        if (trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\''))
        {
            return &trimmed[1..trimmed.len() - 1];
        }
    }
    if let Some(rest) = trimmed.strip_prefix('"').or_else(|| trimmed.strip_prefix('\'')) {
        return rest;
    }
    trimmed
}

/// Parses `#key:value` filter tokens out of `raw` while leaving plain title text and
/// unrecognized `#tokens` intact.
pub fn parse_search_query(raw: &str) -> ParsedSearchQuery {
    let mut text_parts = Vec::new();
    let mut filters = SearchQueryFilters::default();

    for token in tokenize_preserving_quotes(raw) {
        if let Some(after_hash) = token.strip_prefix('#') {
            if let Some((raw_key, raw_val)) = after_hash.split_once(':') {
                if let Some(filter_key) = classify_filter_key(raw_key) {
                    let val = unquote_value(raw_val).trim();
                    if val.is_empty() {
                        // Incomplete token while typing (e.g. "Sonic #year:"): strip from text_query.
                        continue;
                    }
                    match filter_key {
                        FilterKey::Year => {
                            for part in val.split(',') {
                                if let Some(cond) = parse_year_clause(part) {
                                    filters.years.push(cond);
                                }
                            }
                        }
                        FilterKey::Tag => {
                            let terms = parse_comma_terms(val);
                            if !terms.is_empty() {
                                filters.tag_groups.push(terms);
                            }
                        }
                        FilterKey::Provider => {
                            for part in val.split(',') {
                                let canon = canonicalize_provider(part);
                                if !canon.is_empty() && !filters.providers.contains(&canon) {
                                    filters.providers.push(canon);
                                }
                            }
                        }
                        FilterKey::Dev => {
                            let terms = parse_comma_terms(val);
                            if !terms.is_empty() {
                                filters.developers.push(terms);
                            }
                        }
                        FilterKey::Pub => {
                            let terms = parse_comma_terms(val);
                            if !terms.is_empty() {
                                filters.publishers.push(terms);
                            }
                        }
                        FilterKey::Id => {
                            for part in val.split(',') {
                                let p = part.trim().to_ascii_lowercase();
                                if !p.is_empty() {
                                    filters.ids.push(p);
                                }
                            }
                        }
                    }
                    continue;
                }
            }
        }
        text_parts.push(token);
    }

    ParsedSearchQuery {
        text_query: text_parts.join(" "),
        filters,
    }
}

fn extract_four_digit_year(raw: Option<&str>) -> Option<u32> {
    let s = raw?.trim();
    let bytes = s.as_bytes();
    for window in bytes.windows(4) {
        if window.iter().all(|b| b.is_ascii_digit()) {
            if let Ok(txt) = std::str::from_utf8(window) {
                if let Ok(year) = txt.parse::<u32>() {
                    if (1970..=2100).contains(&year) {
                        return Some(year);
                    }
                }
            }
        }
    }
    None
}

impl SearchQueryFilters {
    pub fn is_empty(&self) -> bool {
        self.years.is_empty()
            && self.tag_groups.is_empty()
            && self.providers.is_empty()
            && self.developers.is_empty()
            && self.publishers.is_empty()
            && self.ids.is_empty()
    }

    pub fn exact_year(&self) -> Option<u32> {
        if self.years.len() == 1 {
            if let YearCondition::Exact(y) = self.years[0] {
                return Some(y);
            }
        }
        None
    }

    pub fn provider_mask(&self) -> ProviderMask {
        if self.providers.is_empty() {
            return ProviderMask::all();
        }
        let mut mask = ProviderMask::none();
        for p in &self.providers {
            match p.as_str() {
                "steam" => mask.steam = true,
                "epic_graphql" => mask.epic = true,
                "gog" => mask.gog = true,
                "lutris" => mask.lutris = true,
                "pcgamingwiki" => mask.pcgamingwiki = true,
                "microsoft_store" => mask.microsoft_store = true,
                _ => {}
            }
        }
        if !mask.any() {
            ProviderMask::all()
        } else {
            mask
        }
    }

    pub fn matches_candidate(&self, cand: &MetadataSearchCandidate) -> bool {
        if !self.years.is_empty() {
            let Some(cand_year) = extract_four_digit_year(cand.release_year.as_deref()) else {
                return false;
            };
            if !self.years.iter().any(|cond| cond.matches(cand_year)) {
                return false;
            }
        }

        if !self.tag_groups.is_empty() {
            if cand.genres.is_empty() {
                return false;
            }
            let folded_genres: Vec<String> = cand
                .genres
                .iter()
                .map(|g| fold_unicode_to_ascii(g).to_ascii_lowercase())
                .collect();
            let all_groups_match = self.tag_groups.iter().all(|group| {
                group
                    .iter()
                    .any(|term| folded_genres.iter().any(|g| g.contains(term.as_str())))
            });
            if !all_groups_match {
                return false;
            }
        }

        if !self.providers.is_empty() {
            let cand_provider = canonicalize_provider(&cand.provider);
            if !self.providers.iter().any(|p| p == &cand_provider) {
                return false;
            }
        }

        if !self.developers.is_empty() {
            let Some(ref dev) = cand.developer else {
                return false;
            };
            let folded_dev = fold_unicode_to_ascii(dev).to_ascii_lowercase();
            let matches_dev = self
                .developers
                .iter()
                .all(|group| group.iter().any(|term| folded_dev.contains(term.as_str())));
            if !matches_dev {
                return false;
            }
        }

        if !self.publishers.is_empty() {
            let Some(ref pub_name) = cand.publisher else {
                return false;
            };
            let folded_pub = fold_unicode_to_ascii(pub_name).to_ascii_lowercase();
            let matches_pub = self
                .publishers
                .iter()
                .all(|group| group.iter().any(|term| folded_pub.contains(term.as_str())));
            if !matches_pub {
                return false;
            }
        }

        if !self.ids.is_empty() {
            let cand_id = cand.provider_id.to_ascii_lowercase();
            if !self.ids.iter().any(|id| cand_id.contains(id.as_str())) {
                return false;
            }
        }

        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_candidate(
        title: &str,
        provider: &str,
        provider_id: &str,
        release_year: Option<&str>,
        genres: &[&str],
        developer: Option<&str>,
        publisher: Option<&str>,
    ) -> MetadataSearchCandidate {
        MetadataSearchCandidate {
            provider: provider.to_owned(),
            provider_id: provider_id.to_owned(),
            title: title.to_owned(),
            release_year: release_year.map(ToOwned::to_owned),
            developer: developer.map(ToOwned::to_owned),
            publisher: publisher.map(ToOwned::to_owned),
            description: None,
            genres: genres.iter().map(|g| (*g).to_owned()).collect(),
            cover_url: None,
            preview_url: None,
            hero_url: None,
            logo_url: None,
            extra_assets: Vec::new(),
            confidence: 0.95,
        }
    }

    #[test]
    fn parses_quoted_values_turkish_aliases_and_preserves_unknown_hashes() {
        let parsed = parse_search_query(
            r#"Sonic #1 #unknown:foo #yıl:2006 #tür:action,platformer #dev:"Sonic Team" #yayinci:sega #kaynak:lutris #id:190927 #year:"#,
        );
        assert_eq!(parsed.text_query, "Sonic #1 #unknown:foo");
        assert_eq!(parsed.filters.years, vec![YearCondition::Exact(2006)]);
        assert_eq!(
            parsed.filters.tag_groups,
            vec![vec!["action".to_owned(), "platformer".to_owned()]]
        );
        assert_eq!(
            parsed.filters.developers,
            vec![vec!["sonic team".to_owned()]]
        );
        assert_eq!(parsed.filters.publishers, vec![vec!["sega".to_owned()]]);
        assert_eq!(parsed.filters.providers, vec!["lutris".to_owned()]);
        assert_eq!(parsed.filters.ids, vec!["190927".to_owned()]);
        assert_eq!(parsed.filters.exact_year(), Some(2006));
    }

    #[test]
    fn parses_year_ranges_decades_and_comparisons() {
        let p = parse_search_query(
            "Sonic #year:2000-2009 #year:>=2004 #year:<2010 #year:1990s #year:200x #year:198 #year:2006,2020",
        );
        assert_eq!(
            p.filters.years,
            vec![
                YearCondition::Range(2000, 2009),
                YearCondition::Gte(2004),
                YearCondition::Lt(2010),
                YearCondition::Range(1990, 1999),
                YearCondition::Range(2000, 2009),
                YearCondition::Range(1980, 1989),
                YearCondition::Exact(2006),
                YearCondition::Exact(2020),
            ]
        );
        assert!(p.filters.exact_year().is_none());
    }

    #[test]
    fn matches_candidate_across_all_filter_dimensions() {
        let sonic_06 = sample_candidate(
            "Sonic the Hedgehog",
            "lutris",
            "190927",
            Some("2006"),
            &["Action", "3D Platformer"],
            Some("Sonic Team"),
            Some("SEGA"),
        );
        let sonic_91 = sample_candidate(
            "Sonic the Hedgehog",
            "steam",
            "71113",
            Some("1991"),
            &["Platformer"],
            Some("Sonic Team"),
            Some("SEGA"),
        );

        let f_year = parse_search_query("Sonic #year:2006").filters;
        assert!(f_year.matches_candidate(&sonic_06));
        assert!(!f_year.matches_candidate(&sonic_91));

        // Separate #tag: tokens are ANDed; comma values inside one #tag: are ORed.
        let f_tags = parse_search_query("#tag:action #tag:rpg,platformer").filters;
        assert!(f_tags.matches_candidate(&sonic_06));
        assert!(!f_tags.matches_candidate(&sonic_91));

        let f_provider = parse_search_query("#provider:steam,gog").filters;
        assert!(!f_provider.matches_candidate(&sonic_06));
        assert!(f_provider.matches_candidate(&sonic_91));
        assert_eq!(
            f_provider.provider_mask(),
            ProviderMask {
                steam: true,
                gog: true,
                ..ProviderMask::none()
            }
        );

        let f_dev_pub_id =
            parse_search_query(r#"#dev:"Sonic Team" #pub:sega #id:190927"#).filters;
        assert!(f_dev_pub_id.matches_candidate(&sonic_06));
        assert!(!f_dev_pub_id.matches_candidate(&sonic_91));
    }

    #[test]
    fn maps_gog_product_to_gog_provider() {
        let cand = sample_candidate("Witcher", "gog_product", "123", Some("2007"), &[], None, None);
        let filters = parse_search_query("#provider:gog").filters;
        assert!(filters.matches_candidate(&cand));
    }
}
