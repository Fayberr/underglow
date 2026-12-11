use std::{fs, path::Path};
use underglow_core::rl_swapper::{
    map_editor::apply_arena_look_everywhere,
    upk_engine::{extract_package_guid, find_export_properties, unpack_upk_from_disk},
};
use underglow_core::{
    game::{Install, Platform},
    journal::Journal,
    setup::{apply_game_changes, ArenaLookOp, Setup},
};

#[test]
fn champions_field_look_keeps_train_stations_original_objects() {
    let Some(source) = std::env::var_os("UNDERGLOW_ARENA_TEST_ASSETS") else {
        return;
    };
    let source = Path::new(&source);
    let scratch = tempfile::tempdir().unwrap();
    for file in [
        "CS_P.upk",
        "CS_Field.upk",
        "CS_OOB.upk",
        "CS_OOB2.upk",
        "CS_Grounds.upk",
        "CS_SFX.upk",
        "CS_Lights.upk",
        "TrainStation_Night_P.upk",
    ] {
        fs::copy(source.join(file), scratch.path().join(file)).unwrap();
    }
    let map = scratch.path().join("TrainStation_Night_P.upk");
    let (before, before_raw) = unpack_upk_from_disk(&map).unwrap();
    let donor = fs::read(scratch.path().join("CS_P.upk")).unwrap();

    let (count, failures) = apply_arena_look_everywhere(scratch.path(), "CS_P.upk").unwrap();
    assert_eq!(count, 1, "{failures:?}");
    assert!(failures.is_empty(), "{failures:?}");
    let (after, after_raw) = unpack_upk_from_disk(&map).unwrap();

    assert_eq!(
        extract_package_guid(&before_raw),
        extract_package_guid(&after_raw)
    );
    assert!(after.exports.iter().any(|e| {
        after.export_class_name(e) == "AkBank"
            && after.resolve_name(e.object_name) == "MX_TrainStation_Stingers"
    }));
    assert!(after.exports.len() > before.exports.len());
    for e in &before.exports {
        let current = &after.exports[e.index - 1];
        let class = before.export_class_name(e);
        assert_eq!(
            class,
            after.export_class_name(current),
            "object {}",
            e.index
        );
        assert_eq!(
            before.full_export_path(e.index),
            after.full_export_path(e.index)
        );
        if !matches!(class, "Level" | "StaticMeshComponent") {
            let original = &before.file_bytes[e.serial_offset..e.serial_offset + e.serial_size];
            let actual = &after.file_bytes
                [current.serial_offset..current.serial_offset + current.serial_size];
            assert!(original == actual, "{class} object {} changed", e.index);
        }
    }
    assert_eq!(fs::read(scratch.path().join("CS_P.upk")).unwrap(), donor);
    assert_eq!(
        fs::read(scratch.path().join("TrainStation_Night_P.upk.bak")).unwrap(),
        before_raw
    );
}

#[test]
fn mixed_visuals_use_both_donors_and_restore_through_setup() {
    let Some(source) = std::env::var_os("UNDERGLOW_ARENA_TEST_ASSETS") else {
        return;
    };
    let source = Path::new(&source);
    let temp = tempfile::tempdir().unwrap();
    let cooked = temp.path().join("TAGame/CookedPCConsole");
    fs::create_dir_all(&cooked).unwrap();
    let install = Install {
        platform: Platform::Other,
        exe: temp.path().join("RocketLeague.exe"),
        root: temp.path().to_path_buf(),
        cooked,
    };
    for file in [
        "CS_P.upk",
        "CS_Field.upk",
        "CS_OOB.upk",
        "CS_OOB2.upk",
        "CS_Grounds.upk",
        "CS_SFX.upk",
        "CS_Lights.upk",
        "TrainStation_Night_P.upk",
        "EuroStadium_P.upk",
    ] {
        fs::copy(source.join(file), install.cooked.join(file)).unwrap();
    }
    let map = install.cooked.join("TrainStation_Night_P.upk");
    let original = fs::read(&map).unwrap();
    let setup = Setup {
        arena_look: Some(ArenaLookOp {
            file: "CS_P.upk".into(),
            name: "Champions Field".into(),
        }),
        cage: Some(ArenaLookOp {
            file: "EuroStadium_P.upk".into(),
            name: "Mannfield".into(),
        }),
        ..Setup::default()
    };
    let mut journal = Journal::default();
    let result = apply_game_changes(
        &install,
        &mut journal,
        &[],
        &setup,
        "visuals-test",
        |_, _, _| {},
    );
    assert_eq!(result.report.failed(), 0, "{:?}", result.report);
    let (native, _) = unpack_upk_from_disk(&map).unwrap();
    for source in ["CS_OOB2", "EuroStadium_P"] {
        assert!(
            native
                .imports
                .iter()
                .any(|i| i.outer_index == 0 && native.resolve_name(i.object_name) == source),
            "{source}"
        );
    }
    let components: Vec<_> = native
        .exports
        .iter()
        .filter(|e| {
            native
                .resolve_name(e.object_name)
                .starts_with("UnderglowArenaMesh_")
        })
        .collect();
    assert!(!components.is_empty());
    for component in components {
        let props = find_export_properties(&native, component, &native.file_bytes);
        for name in [
            "CollideActors",
            "BlockActors",
            "BlockZeroExtent",
            "BlockNonZeroExtent",
            "BlockRigidBody",
        ] {
            let prop = props.iter().find(|p| p.name == name).unwrap();
            assert_eq!(
                native.file_bytes[component.serial_offset + prop.value_offset],
                0,
                "{name}"
            );
        }
    }
    let result = apply_game_changes(
        &install,
        &mut journal,
        &[],
        &Setup::default(),
        "visuals-test",
        |_, _, _| {},
    );
    assert_eq!(result.report.failed(), 0);
    assert_eq!(fs::read(&map).unwrap(), original);
    assert!(!install.cooked.join("TutorialTest_K.upk").exists());
}
