use super::*;

#[test]
fn the_latest_redirect_names_the_version() {
    let tagged = |location: &str| release::tagged_version(location, RELEASES_URL);
    let found = |text: &str| tagged(&format!("{RELEASES_URL}/tag/{text}"));
    assert_eq!(found("v0.10.0").unwrap(), Some(version("0.10.0")));
    // Sem release estável, o destino é a própria página.
    assert_eq!(tagged(RELEASES_URL).unwrap(), None);
    for tag in [
        "v4.0.0-rc.1",
        "v4.0.0+x",
        "0.2.0",
        "v0.2",
        "v0.2.0/",
        "v0.2.0?x=1",
        "v0.2.0/../v9.0.0",
        "nightly",
    ] {
        assert!(matches!(found(tag), Err(Error::Response(_))), "{tag}");
    }
    for location in [
        "https://github.com/outro/scriba/releases/tag/v9.0.0",
        "https://github.com/LuizFer1/scriba-falso/releases/tag/v9.0.0",
        "https://example.com/LuizFer1/scriba/releases/tag/v9.0.0",
        "http://github.com/LuizFer1/scriba/releases/tag/v9.0.0",
        "/LuizFer1/scriba/releases/tag/v9.0.0",
        "",
    ] {
        assert!(tagged(location).is_err(), "{location}");
    }
    assert_eq!(
        release::asset_url(RELEASES_URL, &version("1.2.3"), "a.zip"),
        "https://github.com/LuizFer1/scriba/releases/download/v1.2.3/a.zip"
    );
    assert_eq!(
        Platform::WindowsX64.asset(&version("1.2.3")),
        "scriba-1.2.3-windows-x64.zip"
    );
    assert_eq!(
        Platform::LinuxX64.asset(&version("1.2.3")),
        "scriba-1.2.3-linux-x64.tar.gz"
    );
}

#[test]
fn drafts_prereleases_and_releases_without_the_files_are_not_taken() {
    for platform in PLATFORMS {
        let setup = Setup::new(platform);
        // Nenhum release.
        assert_eq!(setup.check("0.1.0").unwrap(), Checked::UpToDate);
        setup.server.release("0.2.0", &secret(), b"new");
        let files = || vec![(platform.asset(&version("3.0.0")), vec![1])];
        setup.server.publish("v3.0.0", true, false, files());
        setup.server.publish("v4.0.0-rc.1", false, true, files());
        assert_eq!(
            setup.check("0.1.0").unwrap(),
            Checked::Ready(version("0.2.0"))
        );
        // O último não tem o que serve para esta plataforma.
        setup.server.publish("v5.0.0", false, false, Vec::new());
        assert_eq!(setup.check("0.2.0").unwrap(), Checked::UpToDate);
        // Mesmo que `latest` apontasse para um pré-lançamento.
        setup
            .server
            .point_latest(&format!("{RELEASES_URL}/tag/v6.0.0-rc.1"));
        assert!(matches!(setup.check("0.1.0"), Err(Error::Response(_))));
    }
}

#[test]
fn nothing_new_costs_one_request() {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.release("0.2.0", &secret(), b"new");
    assert_eq!(setup.check("0.2.0").unwrap(), Checked::UpToDate);
    assert_eq!(*setup.server.asked.borrow(), [latest_url()]);
}

/// Status, cabeçalhos, segundos de espera e se é limite de consultas.
type Refusal<'a> = (u16, &'a [(&'a str, &'a str)], u64, bool);

#[test]
fn a_rate_limit_or_a_server_error_waits_as_asked() {
    let reset = (1_800_000_000 + 1200).to_string();
    let cases: [Refusal; 8] = [
        (429, &[("retry-after", "300")], 300, true),
        (
            403,
            &[
                ("x-ratelimit-remaining", "0"),
                ("x-ratelimit-reset", &reset),
            ],
            1200,
            true,
        ),
        // Com pedidos sobrando, o `reset` não diz nada: espera padrão.
        (
            403,
            &[
                ("x-ratelimit-remaining", "5"),
                ("x-ratelimit-reset", &reset),
            ],
            900,
            true,
        ),
        (429, &[], 900, true),
        (500, &[("x-ratelimit-reset", &reset)], 900, false),
        (503, &[("retry-after", "120")], 120, false),
        // Nem cedo demais, nem além do intervalo normal.
        (429, &[("retry-after", "0")], 60, true),
        (503, &[("retry-after", "999999")], 6 * 3600, false),
    ];
    for (status, headers, seconds, limited) in cases {
        let setup = Setup::new(Platform::WindowsX64);
        setup.server.release("0.2.0", &secret(), b"new");
        setup.server.answer(&latest_url(), status, headers);
        assert_eq!(
            setup.wait_at(noon()),
            (seconds, limited),
            "{status} {headers:?}"
        );
        assert!(setup.nothing_staged());
    }
}

#[test]
fn while_waiting_nothing_is_asked_even_after_reopening() {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.release("0.2.0", &secret(), b"new");
    setup
        .server
        .answer(&latest_url(), 429, &[("retry-after", "600")]);
    assert_eq!(setup.wait_at(noon()), (600, true));
    // O prazo está no disco: outra verificação, outra execução.
    assert_eq!(setup.wait_at(noon() + Duration::from_secs(599)), (1, true));
    assert_eq!(setup.server.asked(), 1);

    setup.server.answers.borrow_mut().clear();
    assert_eq!(
        setup
            .check_at("0.1.0", noon() + Duration::from_secs(600))
            .unwrap(),
        Checked::Ready(version("0.2.0"))
    );
    assert_eq!(State::load(&setup.state()).retry, None);
}

#[test]
fn each_refusal_in_a_row_waits_longer_up_to_the_normal_interval() {
    let setup = Setup::new(Platform::WindowsX64);
    setup.server.answer(&latest_url(), 503, &[]);
    let mut now = noon();
    for minutes in [15, 30, 60, 120, 240, 360, 360] {
        assert_eq!(setup.wait_at(now), (minutes * 60, false));
        now += Duration::from_secs(minutes * 60);
    }
    // Um relógio que voltou não deixa a espera presa.
    setup.server.answers.borrow_mut().clear();
    assert_eq!(
        setup
            .check_at("0.1.0", noon() - Duration::from_secs(86_400))
            .unwrap(),
        Checked::UpToDate
    );
}

#[test]
fn a_limit_while_downloading_waits_too() {
    for suffix in ["", ".sig"] {
        let setup = Setup::new(Platform::LinuxX64);
        setup.server.release("0.2.0", &secret(), b"new");
        let name = setup.platform.asset(&version("0.2.0")) + suffix;
        setup.server.answer(
            &download_url("v0.2.0", &name),
            503,
            &[("retry-after", "90")],
        );
        assert_eq!(setup.wait_at(noon()), (90, false));
        assert!(setup.nothing_staged());
        assert!(!setup.state().join("download").exists());
    }
}

#[test]
fn an_unexpected_answer_is_an_error_and_not_a_wait() {
    for (status, headers) in [
        (200, &[][..]),
        (404, &[]),
        (302, &[]),
        (
            302,
            &[("location", "https://example.com/releases/tag/v9.0.0")],
        ),
    ] {
        let setup = Setup::new(Platform::WindowsX64);
        setup.server.answer(&latest_url(), status, headers);
        assert!(
            matches!(setup.check("0.1.0"), Err(Error::Response(_))),
            "{status} {headers:?}"
        );
        assert_eq!(State::load(&setup.state()).retry, None);
        assert_eq!(setup.server.asked(), 1);
    }
}

#[test]
fn the_placeholder_is_no_key_and_garbage_is_an_error() {
    let config = "# comentário\n\nPLACEHOLDER\n";
    assert_eq!(PublicKey::from_config(config).unwrap(), None);
    let hex = secret().public().to_hex();
    let key = PublicKey::from_config(&format!("# chave\n{hex}\n")).unwrap();
    assert_eq!(key, Some(secret().public()));
    for bad in ["", "# só comentário", "abc", "ç", &"0".repeat(64)] {
        assert!(PublicKey::from_config(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn only_https_or_this_machine_is_asked() {
    for url in [
        "https://api.github.com/x",
        "http://127.0.0.1:8080/x",
        "http://localhost/x",
    ] {
        assert!(allowed_url(url), "{url}");
    }
    for url in [
        "http://example.com/x",
        "http://127.0.0.1.example.com/x",
        "http://127.0.0.1:80@example.com/x",
        "http://localhost@example.com",
        "file:///etc/passwd",
        "ftp://127.0.0.1/x",
    ] {
        assert!(!allowed_url(url), "{url}");
    }
}
