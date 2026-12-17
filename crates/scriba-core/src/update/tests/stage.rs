use super::*;

#[test]
fn a_newer_signed_release_is_staged_and_applied_on_each_platform() {
    for platform in PLATFORMS {
        let setup = Setup::new(platform);
        setup.server.release("0.2.0", &secret(), b"new");
        assert_eq!(
            setup.check("0.1.0").unwrap(),
            Checked::Ready(version("0.2.0"))
        );
        // Verificar de novo não baixa outra vez.
        let asked = setup.server.asked();
        assert_eq!(
            setup.check("0.1.0").unwrap(),
            Checked::Ready(version("0.2.0"))
        );
        assert_eq!(setup.server.asked(), asked + 1);

        let exe = setup.installed();
        let applied = setup.apply("0.1.0", &exe, &Disk).unwrap().unwrap();
        assert_eq!(applied.version, version("0.2.0"));
        assert_eq!(read(&exe), "new");
        assert_eq!(read(&applied.previous), "old");
    }
}

#[test]
fn equal_and_older_versions_are_not_downloaded() {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.release("0.2.0", &secret(), b"new");
    for current in ["0.2.0", "0.3.0", "1.0.0"] {
        assert_eq!(setup.check(current).unwrap(), Checked::UpToDate);
    }
    assert!(setup.nothing_staged());
    assert!(
        setup
            .server
            .asked
            .borrow()
            .iter()
            .all(|url| *url == latest_url())
    );
}

#[test]
fn a_tampered_package_a_wrong_key_and_a_missing_signature_are_refused() {
    for platform in PLATFORMS {
        let name = platform.asset(&version("0.2.0"));

        let setup = Setup::new(platform);
        setup.server.release("0.2.0", &secret(), b"new");
        let mut tampered = setup.server.page("v0.2.0", &name);
        let middle = tampered.len() / 2;
        tampered[middle] ^= 1;
        setup.server.set_page("v0.2.0", &name, tampered);
        assert!(matches!(setup.check("0.1.0"), Err(Error::Signature)));
        assert!(setup.nothing_staged());

        let setup = Setup::new(platform);
        let other = SecretKey::from_seed([8; 32]);
        setup.server.release("0.2.0", &other, b"new");
        assert!(matches!(setup.check("0.1.0"), Err(Error::Signature)));
        assert!(setup.nothing_staged());

        for garbage in [&b""[..], b"zz", &[0xff; 128]] {
            let setup = Setup::new(platform);
            setup.server.release("0.2.0", &secret(), b"new");
            setup
                .server
                .set_page("v0.2.0", &format!("{name}.sig"), garbage.to_vec());
            assert!(matches!(setup.check("0.1.0"), Err(Error::Signature)));
            assert!(setup.nothing_staged());
        }
    }
}

#[test]
fn an_old_signed_package_cannot_pose_as_a_newer_version() {
    let setup = Setup::new(Platform::WindowsX64);
    let key = secret();
    // A assinatura verdadeira da 0.1.0, republicada como 0.2.0.
    let old_name = setup.platform.asset(&version("0.1.0"));
    let old = package(setup.platform, "0.1.0", "0.1.0", b"old");
    let old_signature = key.sign(&old_name, old.as_slice()).unwrap();
    let name = setup.platform.asset(&version("0.2.0"));
    setup.server.publish(
        "v0.2.0",
        false,
        false,
        vec![
            (name.clone(), old),
            (format!("{name}.sig"), old_signature.into_bytes()),
        ],
    );
    assert!(matches!(setup.check("0.1.5"), Err(Error::Signature)));
    assert!(setup.nothing_staged());
}

#[test]
fn a_package_whose_contents_are_another_version_is_refused() {
    for platform in PLATFORMS {
        let setup = Setup::new(platform);
        let name = platform.asset(&version("0.2.0"));
        let content = package(platform, "0.2.0", "0.1.0", b"old");
        let signature = secret().sign(&name, content.as_slice()).unwrap();
        setup.server.publish(
            "v0.2.0",
            false,
            false,
            vec![
                (name.clone(), content),
                (format!("{name}.sig"), signature.into_bytes()),
            ],
        );
        assert!(matches!(setup.check("0.1.0"), Err(Error::Package(_))));
        assert!(setup.nothing_staged());
    }
}

#[test]
fn an_interrupted_download_leaves_nothing_and_the_next_check_retries() {
    let setup = Setup::new(Platform::LinuxX64);
    setup.server.release("0.2.0", &secret(), &[5; 4096]);
    let name = setup.platform.asset(&version("0.2.0"));
    let url = download_url("v0.2.0", &name);
    setup.server.broken.borrow_mut().push(url);
    assert!(matches!(setup.check("0.1.0"), Err(Error::Network(_))));
    assert!(setup.nothing_staged());
    assert!(!setup.state().join("download").exists());

    setup.server.broken.borrow_mut().clear();
    assert_eq!(
        setup.check("0.1.0").unwrap(),
        Checked::Ready(version("0.2.0"))
    );
}

#[test]
fn a_file_cut_short_is_refused_by_the_signature() {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.release("0.2.0", &secret(), b"new");
    let name = setup.platform.asset(&version("0.2.0"));
    let mut short = setup.server.page("v0.2.0", &name);
    short.truncate(short.len() - 3);
    setup.server.set_page("v0.2.0", &name, short);
    assert!(matches!(setup.check("0.1.0"), Err(Error::Signature)));
    assert!(setup.nothing_staged());
}

#[test]
fn what_was_staged_is_checked_again_before_replacing_anything() {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.release("0.2.0", &secret(), b"new");
    setup.check("0.1.0").unwrap();
    let staged = setup
        .state()
        .join("staged")
        .join(setup.platform.asset(&version("0.2.0")));
    let mut bytes = fs::read(&staged).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&staged, bytes).unwrap();

    let exe = setup.installed();
    assert!(matches!(
        setup.apply("0.1.0", &exe, &Disk),
        Err(Error::Signature)
    ));
    assert_eq!(read(&exe), "old");
    assert!(setup.nothing_staged());
}

#[test]
fn an_already_installed_staged_version_is_dropped() {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.release("0.2.0", &secret(), b"new");
    setup.check("0.1.0").unwrap();
    let exe = setup.installed();
    // Instalada por fora, pelo instalador, por exemplo.
    assert_eq!(setup.apply("0.2.0", &exe, &Disk).unwrap(), None);
    assert_eq!(read(&exe), "old");
    assert!(setup.nothing_staged());
}
