use super::*;
const SAMPLE: &[u8] = br#"[
 {"tag_name":"v1.0.0","draft":true,"prerelease":false},
 {"tag_name":"v0.10.1","draft":false,"prerelease":true},
 {"tag_name":"v0.10.0-beta.5","draft":false,"prerelease":false},
 {"tag_name":"0.9.8+abc","draft":false,"prerelease":false,"html_url":"https://invalid.example"},
 {"tag_name":"v0.9.10","draft":false,"prerelease":false},
 {"tag_name":"v50.0.0<script>","draft":false,"prerelease":true},
 {"tag_name":"v40.0.0","prerelease":false}
]"#;

#[test]
fn compare_semantic_channels() {
    assert_eq!(latest(SAMPLE, true).unwrap().unwrap().to_string(), "0.10.1");
    assert_eq!(
        latest(SAMPLE, false).unwrap().unwrap().to_string(),
        "0.9.10"
    );
    assert_eq!(newer(&format!("v{CURRENT}+build123"), true), None);
    assert_eq!(newer(&format!("v{CURRENT}-rc.1"), true), None);
    assert_eq!(newer("0.1.0", true), None);
    assert!(newer("v1.2.0-preview.1", true).is_some());
    assert!(newer("v1.2.0-preview.1", false).is_none());
    assert!(newer("v09.9.9", true).is_none());
    assert_eq!(PAGE, "https://github.com/pyrosensei/IMAGEIN/releases");
}
#[test]
fn invalid_response_is_a_failure() {
    for value in [
        br#"{"message":"rate limited"}"#.as_slice(),
        b"null",
        b"[",
        b"",
    ] {
        assert_eq!(latest(value, true), None);
    }
    assert_eq!(latest(&vec![b' '; MAX_BODY + 1], false), None);
    assert_eq!(latest(b"[]", true), Some(None));
}
fn folder(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!(
            "updates-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
}
#[test]
fn failure_and_concurrent_launches_are_throttled() {
    let root = folder("daily");
    let t = 2000000;
    assert_eq!(
        check(&root, false, t, || {
            assert_eq!(check(&root, true, t, || panic!()), Some(Reply::Skipped));
            None
        }),
        None
    );
    for delta in [0, 1, DAY - 1] {
        assert_eq!(
            check(&root, false, t + delta, || panic!()),
            Some(Reply::Skipped)
        );
    }
    assert!(matches!(
        check(&root, false, t + DAY, || Some(SAMPLE.into())),
        Some(Reply::Checked(Some(_)))
    ));
    let old = read(&cache(&root)).unwrap();
    assert!(check(&root, true, t + DAY + 1, || None).is_none());
    assert_eq!(read(&cache(&root)).unwrap(), old);
    assert_eq!(
        check(&root, true, t + DAY + 2, || Some(b"[]".to_vec())),
        Some(Reply::Checked(None))
    );
    assert_eq!(read(&cache(&root)).unwrap(), "");
}
#[test]
fn disabled_survives_relaunch_and_explicit_check() {
    let root = folder("preferences");
    let mut u = Updates::new(false);
    assert!(u.offline);
    u.root = Some(root.clone());
    u.offline = false;
    u.automatic = true;
    u.toggle();
    assert!(!enabled(&root));
    assert_eq!(
        check(&root, false, 50000, || panic!()),
        Some(Reply::Skipped)
    );
    assert_eq!(
        check(&root, true, 50000, || Some(b"[]".to_vec())),
        Some(Reply::Checked(None))
    );
    assert!(!enabled(&root));
    u.toggle();
    assert!(enabled(&root));
    u.offline = true;
    u.toggle();
    assert!(enabled(&root));
}
