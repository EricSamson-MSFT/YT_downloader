use semver::Version;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseStatus {
    pub latest_version: String,
    pub update_available: bool,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

impl ReleaseStatus {
    pub fn from_json(json: &str, current: &str) -> Result<Self, String> {
        let release: Release =
            serde_json::from_str(json).map_err(|e| format!("Invalid release response: {e}"))?;
        let latest = Version::parse(
            release
                .tag_name
                .strip_prefix('v')
                .unwrap_or(&release.tag_name),
        )
        .map_err(|e| format!("Invalid release version: {e}"))?;
        if release.draft || release.prerelease || !latest.pre.is_empty() {
            return Err("The latest release is not a published stable version.".into());
        }
        let current =
            Version::parse(current).map_err(|e| format!("Invalid installed version: {e}"))?;
        Ok(Self {
            latest_version: latest.to_string(),
            update_available: latest.cmp_precedence(&current).is_gt(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(tag: &str) -> String {
        format!(r#"{{"tag_name":"{tag}","draft":false,"prerelease":false}}"#)
    }

    #[test]
    fn compares_numeric_versions_not_strings() {
        let status = ReleaseStatus::from_json(&response("v0.10.0"), "0.9.9").unwrap();
        assert!(status.update_available);
        assert_eq!(status.latest_version, "0.10.0");
        assert!(
            !ReleaseStatus::from_json(&response("0.9.0"), "0.10.0")
                .unwrap()
                .update_available
        );
    }

    #[test]
    fn equal_versions_and_build_metadata_are_not_updates() {
        for tag in ["v0.1.0", "0.1.0+build.2"] {
            assert!(
                !ReleaseStatus::from_json(&response(tag), "0.1.0")
                    .unwrap()
                    .update_available
            );
        }
        assert!(
            ReleaseStatus::from_json(&response("0.1.0"), "0.1.0-rc.1")
                .unwrap()
                .update_available
        );
    }

    #[test]
    fn rejects_unpublished_prerelease_and_invalid_responses() {
        for json in [
            response("v0.2.0-beta.1"),
            response("not-a-version"),
            r#"{"tag_name":"v0.2.0","draft":true,"prerelease":false}"#.into(),
            r#"{"tag_name":"v0.2.0","draft":false,"prerelease":true}"#.into(),
            "{}".into(),
            "not JSON".into(),
        ] {
            assert!(ReleaseStatus::from_json(&json, "0.1.0").is_err());
        }
    }
}
