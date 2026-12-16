//! The update check (docs/modules/14-packaging-and-release.md): one `GET` of the repository's
//! `releases/latest` page, not followed, whose `Location` names the newest published release.
//!
//! GitHub answers that URL with a redirect to `releases/tag/<tag>` for the newest release that is
//! neither a draft nor marked pre-release. The check reads the tag from the header and never loads
//! the page. A tag that is not `v<major>.<minor>.<patch>` is ignored: the course packs are
//! published under `packs-<date>` tags, and a version with a suffix (`v0.3.0-rc1`) is not offered.
//! The request carries `User-Agent: Parley/<version>` and no other header, and no query string.

use std::cmp::Ordering;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::env::{HttpRequest, Net, NetError};

/// A release version, `major.minor.patch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// Reads `0.9.1` (no suffix, no leading zeros beyond `0`, exactly three numbers).
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.split('.');
        let mut number = || {
            let part = parts.next()?;
            let plain = !part.is_empty()
                && part.bytes().all(|b| b.is_ascii_digit())
                && (part == "0" || !part.starts_with('0'));
            if plain {
                part.parse::<u64>().ok()
            } else {
                None
            }
        };
        let (major, minor, patch) = (number()?, number()?, number()?);
        if parts.next().is_some() {
            return None;
        }
        Some(Version {
            major,
            minor,
            patch,
        })
    }

    /// Reads a release tag: `v` and then a version. Any other tag (`packs-2026-11-05`) is `None`.
    pub fn from_tag(tag: &str) -> Option<Version> {
        Version::parse(tag.strip_prefix('v')?)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch))
    }
}

/// The page that redirects to the newest release of `repo` (a repository URL such as
/// `https://github.com/MH1044/parley`).
pub fn latest_url(repo: &str) -> String {
    format!("{}/releases/latest", repo.trim_end_matches('/'))
}

/// The page that lists the releases, which the notice opens.
pub fn releases_url(repo: &str) -> String {
    format!("{}/releases", repo.trim_end_matches('/'))
}

/// The tag a `Location` value names: its last path segment after `/releases/tag/`.
fn tag_of(location: &str) -> Option<&str> {
    let path = location.split(['?', '#']).next()?;
    let (_, tag) = path.rsplit_once("/releases/tag/")?;
    (!tag.is_empty() && !tag.contains('/')).then_some(tag)
}

/// The version of the newest release when it is newer than `current`; `None` when `current` is
/// the newest or newer, when the newest release is not a plain `v` version, or when the answer
/// does not name a release. A failed request is the transport's error, and is never retried.
pub fn check_update(
    net: &dyn Net,
    current: &Version,
    repo: &str,
) -> Result<Option<Version>, NetError> {
    let request = HttpRequest {
        method: "GET".into(),
        url: latest_url(repo),
        headers: vec![("User-Agent".into(), format!("Parley/{current}"))],
        body: Vec::new(),
    };
    let response = net.send_once(request)?;
    if !(300..400).contains(&response.status) {
        return Ok(None);
    }
    let location = response
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("location"))
        .map(|(_, value)| value.as_str());
    let newest = location.and_then(tag_of).and_then(Version::from_tag);
    Ok(newest.filter(|newest| newest > current))
}

/// What the `update_check` command answers: the newer version's text, or nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateStatus {
    pub available: Option<String>,
}

/// The command's whole behaviour: no request at all in a development build or with the setting
/// off, and a failed request says nothing (a check that cannot reach the network is not an
/// error the learner needs to hear about). `current` is the running version, `repo` the
/// repository URL.
pub fn update_status(
    net: &dyn Net,
    enabled: bool,
    development: bool,
    current: &str,
    repo: &str,
) -> UpdateStatus {
    let nothing = UpdateStatus { available: None };
    if !enabled || development {
        return nothing;
    }
    let Some(current) = Version::parse(current) else {
        return nothing;
    };
    match check_update(net, &current, repo) {
        Ok(Some(newer)) => UpdateStatus {
            available: Some(newer.to_string()),
        },
        _ => nothing,
    }
}

/// The notice for a newer version.
pub fn available_message(version: &Version) -> String {
    format!("Parley {version} is available.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_strictly_and_order_by_number() {
        assert_eq!(Version::parse("0.9.1").unwrap().to_string(), "0.9.1");
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.2.x",
            "1.2.3-rc1",
            "v1.2.3",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert!(Version::parse("0.10.0") > Version::parse("0.9.9"));
        assert_eq!(Version::from_tag("packs-2026-11-05"), None);
        assert_eq!(Version::from_tag("v0.3.0-rc1"), None);
    }

    #[test]
    fn the_tag_is_the_last_segment_of_the_location() {
        let base = "https://github.com/MH1044/parley/releases/tag";
        assert_eq!(tag_of(&format!("{base}/v0.9.1")), Some("v0.9.1"));
        assert_eq!(tag_of(&format!("{base}/v0.9.1?x=1")), Some("v0.9.1"));
        assert_eq!(tag_of("https://github.com/MH1044/parley/releases"), None);
        assert_eq!(tag_of(&format!("{base}/")), None);
    }
}
