use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallSource {
    AptName,
    DebFile,
    FlatpakFile,
    AppImage,
    Tarball,
    WineExe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrustLevel {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallProfile {
    pub source: InstallSource,
    pub preferred: bool,
    pub trust: TrustLevel,
    pub pros: &'static [&'static str],
    pub cons: &'static [&'static str],
    pub extra_warning: Option<&'static str>,
}

impl InstallProfile {
    pub fn for_source(src: InstallSource) -> Self {
        match src {
            InstallSource::AptName => Self {
                source: src,
                preferred: true,
                trust: TrustLevel::High,
                pros: &[
                    "Updates managed by apt",
                    "Integrates cleanly with AIOS base system",
                ],
                cons: &["May pull in extra dependencies"],
                extra_warning: None,
            },
            InstallSource::DebFile => Self {
                source: src,
                preferred: true,
                trust: TrustLevel::Medium,
                pros: &[
                    "Native Debian package",
                    "Can be updated via apt if a repo is configured",
                ],
                cons: &[
                    "Can leave broken deps if upstream is sloppy",
                    "May not auto-update without a repo",
                ],
                extra_warning: None,
            },
            InstallSource::FlatpakFile => Self {
                source: src,
                preferred: false,
                trust: TrustLevel::Medium,
                pros: &["Sandboxed, less likely to break system"],
                cons: &[
                    "Higher disk usage",
                    "Theming and integration may be worse",
                ],
                extra_warning: None,
            },
            InstallSource::AppImage => Self {
                source: src,
                preferred: false,
                trust: TrustLevel::Low,
                pros: &["Self-contained, easy to delete"],
                cons: &[
                    "No automatic updates (manual replace)",
                    "Sometimes missing sandboxing/hardening",
                ],
                extra_warning: Some(
                    "AppImages from random sites may be outdated or insecure.",
                ),
            },
            InstallSource::Tarball => Self {
                source: src,
                preferred: false,
                trust: TrustLevel::Low,
                pros: &["Portable app living in your home directory"],
                cons: &[
                    "No updates unless you replace it manually",
                    "Layout can be weird and fragile depending on upstream",
                ],
                extra_warning: Some(
                    "This is a portable tarball, not a native installer. Prefer .deb/Flatpak if available.",
                ),
            },
            InstallSource::WineExe => Self {
                source: src,
                preferred: false,
                trust: TrustLevel::Low,
                pros: &["Lets you run some Windows-only apps"],
                cons: &[
                    "Compatibility is NOT guaranteed",
                    "Can create large Wine prefixes on disk",
                    "Apps may misbehave or crash",
                ],
                extra_warning: Some(
                    "This is a Windows .exe in Wine. It may not be compatible with AIOS or Linux.",
                ),
            },
        }
    }
}

impl<'de> Deserialize<'de> for InstallProfile {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Helper {
            source: InstallSource,
        }

        let helper = Helper::deserialize(deserializer)?;
        Ok(InstallProfile::for_source(helper.source))
    }
}
