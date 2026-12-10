use std::fs;
use std::path::Path;

// Constants
const VERSION: &str = env!("CARGO_PKG_VERSION");
const PACKAGE: &str = env!("CARGO_PKG_NAME");
const UNRELEASED: &str = "Unreleased";
const CHANGELOG: &str = "CHANGELOG.md";
const LOCKFILE: &str = "Cargo.lock";
const BUILD_SCRIPT: &str = "build.rs";
const INSTALLER: &str = "installer/TrayReveal.iss";
const RELEASE_WORKFLOW: &str = ".github/workflows/release.yml";
// Only used when the script is compiled by hand; the release workflow passes the real version.
const INSTALLER_FALLBACK: &str = "#ifndef AppVersion\n  #define AppVersion \"0.0.0\"\n#endif";
const RELEASE_0_2_0: &str =
    "## [0.2.0] - 2026-12-01\n\n### English\n\n- New\n\n### Deutsch\n\n- Neu\n";

// Helpers
fn read(path: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
        .unwrap_or_else(|error| panic!("reading {path} failed: {error}"))
        .replace("\r\n", "\n")
}

fn changelog_versions(changelog: &str) -> Vec<String> {
    changelog
        .lines()
        .filter_map(|line| line.strip_prefix("## ["))
        .filter_map(|line| line.split_once(']'))
        .map(|(version, _)| version.to_owned())
        .collect()
}

fn changelog_section<'a>(changelog: &'a str, version: &str) -> Option<&'a str> {
    let heading = format!("\n## [{version}]");
    let start = changelog.find(&heading)? + heading.len();
    let rest = &changelog[start..];
    Some(rest.find("\n## [").map_or(rest, |end| &rest[..end]))
}

fn is_bilingual(section: &str) -> bool {
    let (Some(english), Some(german)) = (
        section.find("\n### English\n"),
        section.find("\n### Deutsch\n"),
    ) else {
        return false;
    };
    english < german
        && section[english..german].contains("\n- ")
        && section[german..].contains("\n- ")
}

fn assert_unreleased_is_valid(changelog: &str) {
    let position = changelog_versions(changelog)
        .iter()
        .position(|version| version == UNRELEASED);
    assert!(
        matches!(position, None | Some(0)),
        "[{UNRELEASED}] must be the first section of {CHANGELOG}"
    );
    let section = changelog_section(changelog, UNRELEASED).unwrap_or_default();
    assert!(
        section.trim().is_empty() || is_bilingual(section),
        "the [{UNRELEASED}] entries in {CHANGELOG} need English and Deutsch"
    );
}

fn assert_newest_release_is(changelog: &str, version: &str) {
    let newest = changelog_versions(changelog)
        .into_iter()
        .find(|name| name != UNRELEASED);
    assert!(
        newest.as_deref() == Some(version),
        "the newest version section of {CHANGELOG} must be [{version}], not {newest:?}"
    );
    let section = changelog_section(changelog, version).unwrap_or_default();
    let date = section
        .lines()
        .next()
        .and_then(|heading| heading.strip_prefix(" - "));
    assert!(
        date.is_some_and(is_date),
        "the heading of [{version}] in {CHANGELOG} must be '## [{version}] - YYYY-MM-DD'"
    );
    assert!(
        is_bilingual(section),
        "the [{version}] section of {CHANGELOG} needs English and Deutsch"
    );
}

fn is_date(text: &str) -> bool {
    let number = |part: &str, digits: usize| {
        (part.len() == digits && part.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| part.parse::<u32>().ok())
            .flatten()
    };
    let parts: Vec<&str> = text.split('-').collect();
    let [year, month, day] = parts.as_slice() else {
        return false;
    };
    matches!(
        (number(year, 4), number(month, 2), number(day, 2)),
        (Some(_), Some(1..=12), Some(1..=31))
    )
}

fn is_semantic_version(text: &str) -> bool {
    let (core, suffix) = match text.split_once('-') {
        Some((core, suffix)) => (core, Some(suffix)),
        None => (text, None),
    };
    let parts: Vec<_> = core.split('.').collect();
    let core_is_valid = parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    let suffix_is_valid = suffix.is_none_or(|suffix| {
        !suffix.is_empty()
            && suffix
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.')
    });
    core_is_valid && suffix_is_valid
}

fn contains_version_literal(line: &str) -> bool {
    line.split(|c: char| !c.is_ascii_digit() && c != '.')
        .any(|word| word.split('.').filter(|part| !part.is_empty()).count() >= 3)
}

// Project checks
#[test]
fn version_is_semantic() {
    assert!(
        is_semantic_version(VERSION),
        "{VERSION} is not a semantic version"
    );
}

#[test]
fn lockfile_matches_the_package_version() {
    let entry = format!("name = \"{PACKAGE}\"\nversion = \"{VERSION}\"\n");
    assert!(
        read(LOCKFILE).contains(&entry),
        "{LOCKFILE} has another version of {PACKAGE}"
    );
}

#[test]
fn changelog_keeps_unreleased_on_top() {
    assert_unreleased_is_valid(&read(CHANGELOG));
}

#[test]
fn newest_changelog_section_matches_the_version() {
    assert_newest_release_is(&read(CHANGELOG), VERSION);
}

#[test]
fn executable_takes_the_package_version() {
    let script = read(BUILD_SCRIPT);
    assert!(
        script.contains("env::var(\"CARGO_PKG_VERSION\")"),
        "{BUILD_SCRIPT} must read CARGO_PKG_VERSION"
    );
    for key in ["FileVersion", "ProductVersion"] {
        assert!(
            script.contains(&format!("(\"{key}\", version.as_str())")),
            "{BUILD_SCRIPT} must use the package version for {key}"
        );
    }
}

#[test]
fn installer_takes_the_version_from_the_release_workflow() {
    let installer = read(INSTALLER);
    assert!(
        installer.contains(INSTALLER_FALLBACK),
        "{INSTALLER} must only fall back to 0.0.0 when no AppVersion is passed"
    );
    assert!(
        installer
            .lines()
            .any(|line| line == "AppVersion={#AppVersion}"),
        "{INSTALLER} must use AppVersion"
    );
    for line in installer.replace(INSTALLER_FALLBACK, "").lines() {
        assert!(
            !line.trim_start().starts_with("#define AppVersion"),
            "{INSTALLER} defines its own version: {line}"
        );
        assert!(
            line.starts_with("MinVersion=") || !contains_version_literal(line),
            "{INSTALLER} hard-codes a version: {line}"
        );
    }
}

#[test]
fn release_workflow_uses_the_package_version() {
    let workflow = read(RELEASE_WORKFLOW);
    for expected in [
        "uses: TripleT3005/TripleT3005/actions/release-version@main",
        "VERSION: ${{ needs.version.outputs.version }}",
        "uses: TripleT3005/TripleT3005/actions/inno-setup@main",
        "script: installer/TrayReveal.iss",
        "version: ${{ env.VERSION }}",
        "uses: TripleT3005/TripleT3005/actions/publish-release@main",
        "version: ${{ needs.version.outputs.version }}",
    ] {
        assert!(
            workflow.contains(expected),
            "{RELEASE_WORKFLOW} lacks {expected}"
        );
    }
}

// Helper checks
#[test]
fn changelog_sections_are_parsed() {
    let text = "# Changelog\n\n## [Unreleased]\n\n## [0.2.0] - 2026-12-01\n\nnew\n\n## [0.1.0] - 2026-11-30\n";
    assert_eq!(changelog_versions(text), ["Unreleased", "0.2.0", "0.1.0"]);
    assert_eq!(
        changelog_section(text, "0.2.0"),
        Some(" - 2026-12-01\n\nnew\n")
    );
    assert_eq!(changelog_section(text, "0.3.0"), None);
}

#[test]
fn unreleased_section_is_validated() {
    assert_unreleased_is_valid("# Changelog\n\n## [Unreleased]\n\n## [0.2.0] - 2026-12-01\n");
    assert_unreleased_is_valid("# Changelog\n\n## [0.2.0] - 2026-12-01\n\nnew\n");
    assert_unreleased_is_valid(
        "# Changelog\n\n## [Unreleased]\n\n### English\n\n- New\n\n### Deutsch\n\n- Neu\n\n## [0.2.0] - 2026-12-01\n",
    );
}

#[test]
#[should_panic(expected = "must be the first section")]
fn unreleased_below_a_version_is_rejected() {
    assert_unreleased_is_valid("# Changelog\n\n## [0.2.0] - 2026-12-01\n\n## [Unreleased]\n");
}

#[test]
#[should_panic(expected = "need English and Deutsch")]
fn unreleased_entries_in_one_language_are_rejected() {
    assert_unreleased_is_valid(
        "# Changelog\n\n## [Unreleased]\n\n### English\n\n- New\n\n## [0.2.0] - 2026-12-01\n",
    );
}

#[test]
fn newest_release_section_is_validated() {
    assert_newest_release_is(
        &format!("# Changelog\n\n## [Unreleased]\n\n{RELEASE_0_2_0}\n## [0.1.0] - 2026-11-30\n"),
        "0.2.0",
    );
    assert_newest_release_is(&format!("# Changelog\n\n{RELEASE_0_2_0}"), "0.2.0");
    assert_newest_release_is(
        "# Changelog\n\n## [0.2.0] - 2026-12-01\n\n### English\n\n#### Fixed\n- New\n\n### Deutsch\n\n#### Behoben\n- Neu\n",
        "0.2.0",
    );
}

#[test]
#[should_panic(expected = "must be [0.2.1], not Some(\"0.2.0\")")]
fn version_without_changelog_section_is_rejected() {
    assert_newest_release_is(
        &format!("# Changelog\n\n## [Unreleased]\n\n{RELEASE_0_2_0}"),
        "0.2.1",
    );
}

#[test]
#[should_panic(expected = "must be [0.2.0], not None")]
fn changelog_without_version_sections_is_rejected() {
    assert_newest_release_is("# Changelog\n\n## [Unreleased]\n", "0.2.0");
}

#[test]
#[should_panic(expected = "must be '## [0.2.0] - YYYY-MM-DD'")]
fn version_heading_without_date_is_rejected() {
    assert_newest_release_is(
        &format!(
            "# Changelog\n\n{}",
            RELEASE_0_2_0.replace(" - 2026-12-01", "")
        ),
        "0.2.0",
    );
}

#[test]
#[should_panic(expected = "[0.2.0] section of CHANGELOG.md needs English and Deutsch")]
fn version_section_in_one_language_is_rejected() {
    assert_newest_release_is(
        "# Changelog\n\n## [0.2.0] - 2026-12-01\n\n### English\n\n- New\n",
        "0.2.0",
    );
}

#[test]
#[should_panic(expected = "[0.2.0] section of CHANGELOG.md needs English and Deutsch")]
fn version_section_without_german_entries_is_rejected() {
    assert_newest_release_is(
        "# Changelog\n\n## [0.2.0] - 2026-12-01\n\n### English\n\n- New\n\n### Deutsch\n",
        "0.2.0",
    );
}

#[test]
fn version_helpers_detect_versions() {
    assert!(is_semantic_version("1.2.3"));
    assert!(is_semantic_version("1.2.0-beta.1"));
    assert!(!is_semantic_version("1.2"));
    assert!(!is_semantic_version("1.2.3-"));
    assert!(contains_version_literal("AppVersion=1.1.7"));
    assert!(!contains_version_literal("AppVersion={#AppVersion}"));
    assert!(is_date("2026-12-07"));
    assert!(!is_date("2026-13-01"));
    assert!(!is_date("2026-12-7"));
    assert!(!is_date("07.12.2026"));
    assert!(!is_date("2026-12-07 (beta)"));
}
