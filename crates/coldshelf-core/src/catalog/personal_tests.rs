use crate::catalog::ColdShelfCatalog;
use crate::error::ColdShelfError;
use crate::model::{PersonalGameCopy, PersonalGameData, PersonalGamePatch, PersonalPlayStatus};
use tempfile::tempdir;

fn keys(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

#[test]
fn unambiguous_group_data_survives_addition_and_split() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("catalog.sqlite");
    let mut catalog = ColdShelfCatalog::open(&path).unwrap();
    let copies = catalog
        .reconcile_personal_game_group(&keys(&["steam:42"]))
        .unwrap();
    let data = PersonalGameData {
        favorite: true,
        play_status: PersonalPlayStatus::Playing,
        tags: vec!["Co-op".into()],
        title_override: Some("My title".into()),
        description_override: Some("My description".into()),
        cover_override: Some("personal-artwork:cover".into()),
        hero_override: Some("personal-artwork:hero".into()),
        platform_label: Some("PlayStation 2".into()),
        edition: Some("Deluxe".into()),
        rating: Some(4),
        ..Default::default()
    };
    catalog.save_personal_game_group(&copies, &data).unwrap();
    let group = keys(&["steam:42", "gog:123"]);
    catalog
        .reconcile_personal_game_groups(std::slice::from_ref(&group))
        .unwrap();
    let copies = catalog.reconcile_personal_game_group(&group).unwrap();
    assert!(copies.iter().all(|copy| copy.data.as_ref() == Some(&data)));
    drop(catalog);
    let mut catalog = ColdShelfCatalog::open(&path).unwrap();
    catalog
        .reconcile_personal_game_groups(&[keys(&["steam:42"]), keys(&["gog:123"])])
        .unwrap();
    let split = catalog
        .reconcile_personal_game_group(&keys(&["gog:123"]))
        .unwrap();
    assert_eq!(split[0].data.as_ref(), Some(&data));
}

#[test]
fn personal_labels_and_rating_validate_and_bulk_clear_without_losing_other_fields() {
    let dir = tempdir().unwrap();
    let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let group = keys(&["steam:42"]);
    let copies = catalog.reconcile_personal_game_group(&group).unwrap();
    let mut data = PersonalGameData {
        platform_label: Some(" Windows ".into()),
        edition: Some(" Deluxe ".into()),
        rating: Some(4),
        notes: "Keep notes".into(),
        collections: vec!["Weekend".into()],
        ..Default::default()
    };
    catalog.save_personal_game_group(&copies, &data).unwrap();
    let current = catalog.reconcile_personal_game_group(&group).unwrap();
    assert_eq!(current[0].data.as_ref().unwrap().platform_label.as_deref(), Some("Windows"));
    assert_eq!(current[0].data.as_ref().unwrap().edition.as_deref(), Some("Deluxe"));
    data.rating = Some(6);
    assert!(catalog.save_personal_game_group(&current, &data).is_err());
    assert!(catalog.patch_personal_game_groups(std::slice::from_ref(&current),
        &PersonalGamePatch { edition: Some("Bad\nlabel".into()), ..Default::default() }).is_err());
    assert_eq!(catalog.reconcile_personal_game_group(&group).unwrap(), current);
    let changed = catalog.patch_personal_game_groups(&[current],
        &PersonalGamePatch { platform_label: Some("".into()), edition: Some("".into()), rating: Some(0), ..Default::default() }).unwrap();
    let cleared = changed[0].data.as_ref().unwrap();
    assert!(cleared.rating.is_none());
    assert!(cleared.platform_label.is_none());
    assert!(cleared.edition.is_none());
    assert_eq!(cleared.notes, "Keep notes");
    assert_eq!(cleared.collections, vec!["Weekend"]);
    let history = catalog.personal_game_history(&group).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].data.rating, Some(4));
}

#[test]
fn stale_group_membership_rejects_reconciliation_and_rolls_back_saves() {
    let dir = tempdir().unwrap();
    let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let original = [keys(&["steam:42"]), keys(&["gog:1"])];
    catalog.reconcile_personal_game_groups(&original).unwrap();
    let steam = catalog.reconcile_personal_game_group(&original[0]).unwrap();
    let gog = catalog.reconcile_personal_game_group(&original[1]).unwrap();

    let merged = keys(&["steam:42", "gog:1"]);
    catalog.reconcile_personal_game_groups(&[merged]).unwrap();
    assert!(matches!(
        catalog.reconcile_personal_game_group(&original[0]),
        Err(ColdShelfError::PersonalDataConflict)
    ));
    assert!(matches!(
        catalog.save_personal_game_group(&steam, &PersonalGameData::default()),
        Err(ColdShelfError::PersonalDataConflict)
    ));
    assert!(matches!(
        catalog.patch_personal_game_groups(
            &[steam, gog],
            &PersonalGamePatch {
                favorite: Some(true),
                ..Default::default()
            }
        ),
        Err(ColdShelfError::PersonalDataConflict)
    ));
    let joined = catalog
        .reconcile_personal_game_group(&keys(&["gog:1", "steam:42"]))
        .unwrap();
    assert!(joined.iter().all(|copy| copy.data.is_none()));
    catalog.reconcile_personal_game_groups(&[]).unwrap();
    assert!(matches!(
        catalog.save_personal_game_group(&joined, &PersonalGameData::default()),
        Err(ColdShelfError::PersonalDataConflict)
    ));
}

#[test]
fn conflicting_group_is_not_overwritten_and_stale_saves_fail() {
    let dir = tempdir().unwrap();
    let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let a = catalog
        .reconcile_personal_game_group(&keys(&["steam:42"]))
        .unwrap();
    let b = catalog
        .reconcile_personal_game_group(&keys(&["gog:123"]))
        .unwrap();
    let data_a = PersonalGameData {
        favorite: true,
        ..Default::default()
    };
    let data_b = PersonalGameData {
        notes: "Different".into(),
        ..Default::default()
    };
    catalog.save_personal_game_group(&a, &data_a).unwrap();
    catalog.save_personal_game_group(&b, &data_b).unwrap();
    let group = keys(&["steam:42", "gog:123", "epic:456"]);
    let copies = catalog.reconcile_personal_game_group(&group).unwrap();
    assert_eq!(copies.iter().filter(|copy| copy.data.is_none()).count(), 1);
    assert!(copies
        .iter()
        .any(|copy| copy.data.as_ref() == Some(&data_a)));
    assert!(copies
        .iter()
        .any(|copy| copy.data.as_ref() == Some(&data_b)));
    assert!(matches!(
        catalog.save_personal_game_group(&a, &data_b),
        Err(ColdShelfError::PersonalDataConflict)
    ));
    catalog.save_personal_game_group(&copies, &data_b).unwrap();
    let history = catalog.personal_game_history(&group).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].game_key, "steam:42");
    assert_eq!(history[0].data, data_a);
    assert!(catalog
        .reconcile_personal_game_group(&group)
        .unwrap()
        .iter()
        .all(|copy| copy.data.as_ref() == Some(&data_b)));
}

#[test]
fn bulk_edit_preserves_each_previous_value_and_rolls_back_history_on_failure() {
    let dir = tempdir().unwrap();
    let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let a = catalog
        .reconcile_personal_game_group(&keys(&["steam:42"]))
        .unwrap();
    let b = catalog
        .reconcile_personal_game_group(&keys(&["gog:1"]))
        .unwrap();
    let data = PersonalGameData {
        notes: "keep me".into(),
        ..Default::default()
    };
    catalog.save_personal_game_group(&a, &data).unwrap();
    let current_a = catalog
        .reconcile_personal_game_group(&keys(&["steam:42"]))
        .unwrap();
    catalog.save_personal_game_group(&b, &data).unwrap();
    let patch = PersonalGamePatch {
        favorite: Some(true),
        ..Default::default()
    };
    assert!(catalog
        .patch_personal_game_groups(&[current_a.clone(), b], &patch)
        .is_err());
    assert!(catalog
        .personal_game_history(&keys(&["steam:42"]))
        .unwrap()
        .is_empty());
    catalog
        .patch_personal_game_groups(&[current_a], &patch)
        .unwrap();
    assert_eq!(
        catalog.personal_game_history(&keys(&["steam:42"])).unwrap()[0].data,
        data
    );
}

#[test]
fn invalid_or_duplicate_keys_are_rejected() {
    let dir = tempdir().unwrap();
    let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    assert!(catalog.reconcile_personal_game_group(&[]).is_err());
    assert!(catalog
        .reconcile_personal_game_group(&keys(&["unknown:42"]))
        .is_err());
    assert!(catalog
        .reconcile_personal_game_group(&keys(&["steam: "]))
        .is_err());
    let copy = PersonalGameCopy {
        game_key: "steam:42".into(),
        data: None,
    };
    assert!(catalog
        .save_personal_game_group(&[copy.clone(), copy], &PersonalGameData::default())
        .is_err());
}

#[test]
fn bulk_patch_preserves_unselected_fields_and_clears_explicitly_selected_tags() {
    let dir = tempdir().unwrap();
    let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let a = catalog
        .reconcile_personal_game_group(&keys(&["steam:42"]))
        .unwrap();
    let b = catalog
        .reconcile_personal_game_group(&keys(&["gog:1"]))
        .unwrap();
    catalog
        .save_personal_game_group(
            &a,
            &PersonalGameData {
                notes: "first".into(),
                tags: vec!["old".into()],
                ..Default::default()
            },
        )
        .unwrap();
    catalog
        .save_personal_game_group(
            &b,
            &PersonalGameData {
                notes: "second".into(),
                collections: vec!["keep".into()],
                ..Default::default()
            },
        )
        .unwrap();
    let a = catalog
        .reconcile_personal_game_group(&keys(&["steam:42"]))
        .unwrap();
    let b = catalog
        .reconcile_personal_game_group(&keys(&["gog:1"]))
        .unwrap();
    let changed = catalog
        .patch_personal_game_groups(
            &[a, b],
            &PersonalGamePatch {
                favorite: Some(true),
                tags: Some(vec![]),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(changed[0].data.as_ref().unwrap().notes, "first");
    assert_eq!(changed[1].data.as_ref().unwrap().notes, "second");
    assert_eq!(changed[1].data.as_ref().unwrap().collections, vec!["keep"]);
    assert!(changed
        .iter()
        .all(|copy| copy.data.as_ref().unwrap().favorite
            && copy.data.as_ref().unwrap().tags.is_empty()));
}

#[test]
fn bulk_patch_rolls_back_if_any_group_is_stale_or_conflicting() {
    let dir = tempdir().unwrap();
    let mut catalog = ColdShelfCatalog::open(&dir.path().join("catalog.sqlite")).unwrap();
    let a = catalog
        .reconcile_personal_game_group(&keys(&["steam:42"]))
        .unwrap();
    let b = catalog
        .reconcile_personal_game_group(&keys(&["gog:1"]))
        .unwrap();
    catalog
        .save_personal_game_group(
            &b,
            &PersonalGameData {
                notes: "changed".into(),
                ..Default::default()
            },
        )
        .unwrap();
    let patch = PersonalGamePatch {
        favorite: Some(true),
        ..Default::default()
    };
    assert!(matches!(
        catalog.patch_personal_game_groups(&[a.clone(), b], &patch),
        Err(ColdShelfError::PersonalDataConflict)
    ));
    assert_eq!(
        catalog
            .reconcile_personal_game_group(&keys(&["steam:42"]))
            .unwrap(),
        a
    );
    assert!(catalog
        .patch_personal_game_groups(&[a.clone(), a], &patch)
        .is_err());
}
