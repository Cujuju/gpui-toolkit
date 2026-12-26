use super::*;
use crate::fixtures::{
    CONTEXT, FakeGitHub, FakeRelease, NIGHTLY, REPO, STABLE, public_pem, response,
};

fn find(releases: &[FakeRelease], channel: UpdateChannel, current: &str) -> Result<Option<String>> {
    let github = FakeGitHub::new(releases);
    let transport = |request: &Request<'_>| github.get(request);
    let found = feed(&transport, channel).find(&Version::parse(current).unwrap())?;
    Ok(found.map(|found| found.release.version.as_str().into()))
}

fn feed(transport: &dyn Transport, channel: UpdateChannel) -> Feed<'_> {
    Feed {
        transport,
        repo: REPO,
        channel,
        platform: UpdatePlatform::Win32,
        arch: "x64",
        public_key: public_pem(),
        context: CONTEXT,
    }
}

#[test]
fn channels_see_their_own_newest_release() {
    let releases = [
        FakeRelease::stable("0.2.0", "stable"),
        FakeRelease::nightly("0.3.0", "nightly"),
    ];
    let found = |channel, current| find(&releases, channel, current).unwrap();
    assert_eq!(found(STABLE, "0.1.0").as_deref(), Some("0.2.0"));
    assert_eq!(found(NIGHTLY, "0.1.0").as_deref(), Some("0.3.0"));
    assert_eq!(found(STABLE, "0.2.0"), None);
    // A nightly user who switches to stable is never downgraded.
    assert_eq!(found(STABLE, "0.3.0"), None);
    assert_eq!(find(&[], STABLE, "0.1.0").unwrap(), None);
    assert_eq!(find(&[], NIGHTLY, "0.1.0").unwrap(), None);
}

#[test]
fn releases_without_this_build_and_drafts_are_skipped() {
    let build = |version, platform, arch| FakeRelease {
        builds: vec![(platform, arch, b"other".into())],
        ..FakeRelease::nightly(version, "")
    };
    let releases = [
        FakeRelease::nightly("0.3.0", "nightly"),
        build("0.4.0", UpdatePlatform::Darwin, "arm64"),
        build("0.5.0", UpdatePlatform::Win32, "arm64"),
        FakeRelease {
            draft: true,
            ..FakeRelease::nightly("0.6.0", "draft")
        },
    ];
    let found = find(&releases, NIGHTLY, "0.1.0").unwrap();
    assert_eq!(found.as_deref(), Some("0.3.0"));
}

#[test]
fn an_unfinished_upload_never_hides_an_older_update() {
    let releases = ["0.2.0", "0.3.0"].map(|version| FakeRelease::nightly(version, version));
    let github = FakeGitHub::new(&releases);
    let current = Version::parse("0.1.0").unwrap();
    let find = |state: &'static str, size: u64| {
        let transport = |request: &Request<'_>| {
            let answer = github.get(request)?;
            if !request.url.contains("per_page") {
                return Ok(answer);
            }
            let body = answer.bytes().unwrap();
            let mut list: serde_json::Value = serde_json::from_slice(&body).unwrap();
            for asset in list[0]["assets"].as_array_mut().unwrap() {
                if asset["name"] == "update-win32.json" {
                    asset["state"] = state.into();
                    asset["size"] = size.into();
                }
            }
            Ok(response(HTTP_OK, None, serde_json::to_vec(&list).unwrap()))
        };
        let found = feed(&transport, NIGHTLY).find(&current).unwrap().unwrap();
        found.release.version.as_str().to_owned()
    };
    assert_eq!(find("uploaded", 100), "0.3.0");
    assert_eq!(find("starter", 100), "0.2.0");
    assert_eq!(find("uploaded", 0), "0.2.0");
}

#[test]
fn listings_signed_for_another_app_are_rejected() {
    let foreign = FakeRelease {
        context: "other-app-v1",
        ..FakeRelease::stable("0.2.0", "stable")
    };
    let error = find(&[foreign], STABLE, "0.1.0").unwrap_err().to_string();
    assert!(error.contains("signature is not valid"), "{error}");
}

#[test]
fn a_manifest_cannot_be_moved_to_another_release() {
    let github = FakeGitHub::new(&[FakeRelease::stable("0.2.0", "old")]);
    let newer = FakeGitHub::new(&[FakeRelease::stable("0.9.0", "new")]);
    let transport = |request: &Request<'_>| {
        if request.url.ends_with("update-win32.json") {
            let url = "https://example.test/0.2.0/update-win32.json";
            return github.get(&Request { url, headers: &[] });
        }
        newer.get(request)
    };
    let current = Version::parse("0.1.0").unwrap();
    let error = feed(&transport, STABLE).find(&current).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("carries a manifest for win32 0.2.0")
    );
}

#[test]
fn server_failures_are_errors_not_missing_updates() {
    const RATE_LIMITED: u16 = 403;
    let transport = |_: &Request<'_>| Ok(response(RATE_LIMITED, None, Vec::new()));
    let current = Version::parse("0.1.0").unwrap();
    let error = feed(&transport, NIGHTLY).find(&current).unwrap_err();
    assert!(error.to_string().contains("GitHub answered 403"));
}
