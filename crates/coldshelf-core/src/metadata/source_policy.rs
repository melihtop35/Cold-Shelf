//! Per-field metadata source preferences and safe field-level candidate merging (Phase 2.26).

use crate::metadata::matcher::MIN_MATCH_CONFIDENCE;
use crate::model::{GameRichMetadata, MetadataSearchCandidate, StoreKind};
use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

/// Preferred upstream or local metadata provider for a specific field category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum MetadataSourceId {
    #[default]
    Auto,
    NativeStore,
    Steam,
    Gog,
    Epic,
    #[serde(rename = "pcgamingwiki")]
    PcGamingWiki,
    Lutris,
    Wikipedia,
    MicrosoftStore,
    Disabled,
}

/// Per-field metadata source preferences stored in `AppSettings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MetadataFieldSources {
    #[serde(default)]
    pub description: MetadataSourceId,
    #[serde(default)]
    pub developer_publisher: MetadataSourceId,
    #[serde(default)]
    pub release_year: MetadataSourceId,
    #[serde(default)]
    pub genres: MetadataSourceId,
    #[serde(default)]
    pub artwork: MetadataSourceId,
    #[serde(default = "default_true")]
    pub preserve_existing_fields_on_refresh: bool,
}

impl Default for MetadataFieldSources {
    fn default() -> Self {
        Self {
            description: MetadataSourceId::Auto,
            developer_publisher: MetadataSourceId::Auto,
            release_year: MetadataSourceId::Auto,
            genres: MetadataSourceId::Auto,
            artwork: MetadataSourceId::Auto,
            preserve_existing_fields_on_refresh: true,
        }
    }
}

/// Maps a copy's `StoreKind` to the normalized metadata candidate provider identifier.
pub fn native_store_provider(store: StoreKind) -> Option<&'static str> {
    match store {
        StoreKind::Steam => Some("steam"),
        StoreKind::Gog => Some("gog"),
        StoreKind::Epic => Some("epic_graphql"),
        StoreKind::Xbox => Some("microsoft_store"),
        StoreKind::Amazon => Some("amazon"),
        _ => None,
    }
}

/// Returns whether a provider string (`steam`, `gog`, `pcgamingwiki`, etc.) matches a configured source preference.
pub fn source_matches_provider(
    source: MetadataSourceId,
    provider: &str,
    native_store: StoreKind,
) -> bool {
    let norm = provider.trim().to_ascii_lowercase();
    match source {
        MetadataSourceId::Auto => true,
        MetadataSourceId::Disabled => false,
        MetadataSourceId::NativeStore => {
            native_store_provider(native_store).is_some_and(|native| norm == native)
        }
        MetadataSourceId::Steam => norm == "steam",
        MetadataSourceId::Gog => norm == "gog",
        MetadataSourceId::Epic => norm == "epic" || norm == "epic_graphql",
        MetadataSourceId::PcGamingWiki => norm == "pcgamingwiki",
        MetadataSourceId::Lutris => norm == "lutris",
        MetadataSourceId::Wikipedia => norm == "wikipedia",
        MetadataSourceId::MicrosoftStore => norm == "microsoft_store",
    }
}

fn select_best_candidate(
    candidates: &[MetadataSearchCandidate],
    source: MetadataSourceId,
    native_store: StoreKind,
    has_field: impl Fn(&MetadataSearchCandidate) -> bool,
) -> Option<&MetadataSearchCandidate> {
    if source == MetadataSourceId::Disabled {
        return None;
    }
    let eligible: Vec<&MetadataSearchCandidate> = candidates
        .iter()
        .filter(|c| c.confidence >= MIN_MATCH_CONFIDENCE && has_field(c))
        .collect();
    if eligible.is_empty() {
        return None;
    }
    eligible
        .into_iter()
        .filter(|c| source_matches_provider(source, &c.provider, native_store))
        .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
}

fn can_write_field(is_empty: bool, meta: &GameRichMetadata, policy: &MetadataFieldSources) -> bool {
    is_empty || (!meta.user_locked && !policy.preserve_existing_fields_on_refresh)
}

/// Merges text metadata fields from scored provider candidates onto `meta` according to
/// `policy`, returning the highest-priority artwork candidate (or `None` when artwork fetching is disabled).
pub fn apply_field_level_candidates(
    meta: &mut GameRichMetadata,
    candidates: &[MetadataSearchCandidate],
    native_store: StoreKind,
    policy: &MetadataFieldSources,
) -> Option<MetadataSearchCandidate> {
    if can_write_field(meta.description.is_none(), meta, policy) {
        if let Some(cand) = select_best_candidate(candidates, policy.description, native_store, |c| {
            c.description
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
        }) {
            meta.description = cand.description.clone();
        }
    }

    if can_write_field(meta.developer.is_none(), meta, policy) {
        if let Some(cand) = select_best_candidate(
            candidates,
            policy.developer_publisher,
            native_store,
            |c| c.developer.as_deref().is_some_and(|s| !s.trim().is_empty()),
        ) {
            meta.developer = cand.developer.clone();
        }
    }

    if can_write_field(meta.publisher.is_none(), meta, policy) {
        if let Some(cand) = select_best_candidate(
            candidates,
            policy.developer_publisher,
            native_store,
            |c| c.publisher.as_deref().is_some_and(|s| !s.trim().is_empty()),
        ) {
            meta.publisher = cand.publisher.clone();
        }
    }

    if can_write_field(meta.release_year.is_none(), meta, policy) {
        if let Some(cand) = select_best_candidate(
            candidates,
            policy.release_year,
            native_store,
            |c| {
                c.release_year
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty())
            },
        ) {
            meta.release_year = cand.release_year.clone();
        }
    }

    if can_write_field(meta.genres.is_empty(), meta, policy) {
        if let Some(cand) = select_best_candidate(candidates, policy.genres, native_store, |c| {
            !c.genres.is_empty()
        }) {
            meta.genres = cand.genres.clone();
        }
    }

    select_best_candidate(candidates, policy.artwork, native_store, |c| {
        c.cover_url.is_some()
            || c.hero_url.is_some()
            || c.logo_url.is_some()
            || !c.extra_assets.is_empty()
    })
    .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::CURRENT_METADATA_SCHEMA_VERSION;
    use chrono::Utc;

    #[allow(clippy::too_many_arguments)]
    fn candidate(
        provider: &str,
        confidence: f64,
        description: Option<&str>,
        developer: Option<&str>,
        publisher: Option<&str>,
        release_year: Option<&str>,
        genres: &[&str],
        cover_url: Option<&str>,
    ) -> MetadataSearchCandidate {
        MetadataSearchCandidate {
            provider: provider.to_owned(),
            provider_id: format!("{provider}-1"),
            title: "Chrono Odyssey".to_owned(),
            description: description.map(str::to_owned),
            developer: developer.map(str::to_owned),
            publisher: publisher.map(str::to_owned),
            release_year: release_year.map(str::to_owned),
            genres: genres.iter().map(|g| (*g).to_owned()).collect(),
            cover_url: cover_url.map(str::to_owned),
            preview_url: None,
            hero_url: None,
            logo_url: None,
            extra_assets: vec![],
            confidence,
        }
    }

    fn empty_meta(user_locked: bool) -> GameRichMetadata {
        GameRichMetadata {
            game_key: "gog:123".to_owned(),
            title: "Chrono Odyssey".to_owned(),
            description: None,
            developer: None,
            publisher: None,
            franchise: None,
            canonical_id: if user_locked {
                Some("gog:123".to_owned())
            } else {
                None
            },
            release_year: None,
            genres: vec![],
            cover_path: None,
            cover_aspect: None,
            cover_width: None,
            cover_height: None,
            hero_path: None,
            logo_path: None,
            icon_path: None,
            gallery_assets: vec![],
            source: "local".to_owned(),
            match_confidence: None,
            user_locked,
            schema_version: CURRENT_METADATA_SCHEMA_VERSION,
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn field_level_policy_selects_configured_sources_handles_disabled_and_native_store() {
        let candidates = vec![
            candidate(
                "steam",
                0.96,
                Some("Steam store blurb"),
                Some("Steam Studio"),
                Some("Steam Pub"),
                Some("2021"),
                &["Action"],
                Some("https://example.invalid/steam-cover.jpg"),
            ),
            candidate(
                "gog",
                0.91,
                Some("GOG storefront description"),
                Some("GOG Dev"),
                Some("GOG Pub"),
                Some("2020"),
                &["RPG", "Classic"],
                Some("https://example.invalid/gog-cover.jpg"),
            ),
            candidate(
                "pcgamingwiki",
                0.92,
                Some("PCGW overview"),
                Some("Original Devs"),
                Some("Original Publishers"),
                None,
                &["Sci-Fi RPG"],
                None,
            ),
            candidate(
                "wikipedia",
                0.88,
                Some("Wikipedia article summary"),
                None,
                None,
                Some("2019"),
                &[],
                None,
            ),
        ];

        let policy = MetadataFieldSources {
            description: MetadataSourceId::Wikipedia,
            developer_publisher: MetadataSourceId::PcGamingWiki,
            release_year: MetadataSourceId::Steam,
            genres: MetadataSourceId::NativeStore,
            artwork: MetadataSourceId::Disabled,
            preserve_existing_fields_on_refresh: true,
        };

        let mut meta = empty_meta(false);
        let art = apply_field_level_candidates(&mut meta, &candidates, StoreKind::Gog, &policy);
        assert_eq!(meta.description.as_deref(), Some("Wikipedia article summary"));
        assert_eq!(meta.developer.as_deref(), Some("Original Devs"));
        assert_eq!(meta.publisher.as_deref(), Some("Original Publishers"));
        assert_eq!(meta.release_year.as_deref(), Some("2021"));
        assert_eq!(meta.genres, vec!["RPG", "Classic"]);
        assert!(art.is_none());
    }

    #[test]
    fn preserve_existing_fields_and_user_locked_identities_are_respected_on_refresh() {
        let candidates = vec![candidate(
            "steam",
            0.95,
            Some("Updated Steam description"),
            Some("New Studio"),
            Some("New Publisher"),
            Some("2025"),
            &["Strategy"],
            Some("https://example.invalid/cover.jpg"),
        )];

        // With preserve_existing_fields_on_refresh = true, non-empty fields stay untouched while gaps fill.
        let mut unlocked = empty_meta(false);
        unlocked.description = Some("Kept existing description".to_owned());
        apply_field_level_candidates(
            &mut unlocked,
            &candidates,
            StoreKind::Steam,
            &MetadataFieldSources {
                preserve_existing_fields_on_refresh: true,
                ..Default::default()
            },
        );
        assert_eq!(unlocked.description.as_deref(), Some("Kept existing description"));
        assert_eq!(unlocked.developer.as_deref(), Some("New Studio"));

        // With preserve_existing_fields_on_refresh = false, unlocked fields can be refreshed...
        apply_field_level_candidates(
            &mut unlocked,
            &candidates,
            StoreKind::Steam,
            &MetadataFieldSources {
                description: MetadataSourceId::Steam,
                preserve_existing_fields_on_refresh: false,
                ..Default::default()
            },
        );
        assert_eq!(unlocked.description.as_deref(), Some("Updated Steam description"));

        // ...while user_locked records NEVER overwrite existing fields or canonical_id!
        let mut locked = empty_meta(true);
        locked.description = Some("User-locked description".to_owned());
        apply_field_level_candidates(
            &mut locked,
            &candidates,
            StoreKind::Steam,
            &MetadataFieldSources {
                description: MetadataSourceId::Steam,
                preserve_existing_fields_on_refresh: false,
                ..Default::default()
            },
        );
        assert_eq!(locked.description.as_deref(), Some("User-locked description"));
        assert_eq!(locked.canonical_id.as_deref(), Some("gog:123"));
        assert_eq!(locked.developer.as_deref(), Some("New Studio"));
    }

    #[test]
    fn native_and_artwork_paths_cannot_bypass_disabled_or_selected_text_sources() {
        let dir = tempfile::tempdir().unwrap();
        let cand = candidate("steam", 0.99, Some("Store description"), Some("Store dev"),
            Some("Store pub"), Some("2025"), &["Action"], Some("https://example.invalid/cover.jpg"));
        let policy = MetadataFieldSources {
            description: MetadataSourceId::Wikipedia,
            developer_publisher: MetadataSourceId::Disabled,
            release_year: MetadataSourceId::Disabled,
            genres: MetadataSourceId::Disabled,
            artwork: MetadataSourceId::Disabled,
            preserve_existing_fields_on_refresh: false,
        };
        let mut meta = empty_meta(false);
        super::super::pipeline::apply_policy_candidate(
            &mut meta, &cand, None, dir.path(), &mut None, (&policy, StoreKind::Steam),
        );
        assert!(meta.description.is_none());
        assert!(meta.developer.is_none());
        assert!(meta.publisher.is_none());
        assert!(meta.release_year.is_none());
        assert!(meta.genres.is_empty());
        assert!(meta.gallery_assets.is_empty());

        let policy = MetadataFieldSources { artwork: MetadataSourceId::Auto, ..policy };
        super::super::pipeline::apply_policy_candidate(
            &mut meta, &cand, None, dir.path(), &mut None, (&policy, StoreKind::Steam),
        );
        assert!(!meta.gallery_assets.is_empty());
        assert!(meta.description.is_none());
        assert!(meta.developer.is_none());
        assert!(meta.genres.is_empty());
    }

    #[test]
    fn selected_source_missing_or_low_confidence_does_not_use_another_provider() {
        let candidates = [
            candidate("steam", 0.99, Some("Steam"), None, None, None, &[], None),
            candidate("wikipedia", 0.2, Some("Unrelated"), None, None, None, &[], None),
        ];
        let mut meta = empty_meta(false);
        apply_field_level_candidates(&mut meta, &candidates, StoreKind::Gog,
            &MetadataFieldSources { description: MetadataSourceId::Wikipedia, ..Default::default() });
        assert!(meta.description.is_none());
    }
}
