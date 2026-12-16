use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde::Deserialize;
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

const OWNER: &str = "BatchRouter";
const METADATA_LIMIT: u64 = 2 * 1024 * 1024;
const ARCHIVE_LIMIT: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub repo: Option<&'static str>,
    asset_pattern: &'static str,
}

pub const TOOLS: &[Tool] = &[
    Tool {
        id: "diskwiz",
        name: "DiskWiz",
        summary: "Inspect disks, review partitions, and plan new disk images.",
        repo: Some("DiskWiz"),
        asset_pattern: "diskwiz-{version}-x86_64-pc-windows-msvc.zip",
    },
    Tool {
        id: "searchwiz",
        name: "SearchWiz",
        summary: "Index and find files and folders by name.",
        repo: Some("SearchWiz"),
        asset_pattern: "searchwiz-windows-x64-portable.zip",
    },
    Tool {
        id: "spacewiz",
        name: "SpaceWiz",
        summary: "Visualize disk usage and find large files and folders.",
        repo: Some("SpaceWiz"),
        asset_pattern: "spacewiz-x86_64-pc-windows-msvc.zip",
    },
    Tool {
        id: "zipwiz",
        name: "ZipWiz",
        summary: "Browse, create, and extract archives.",
        repo: Some("ZipWiz"),
        asset_pattern: "zipwiz-windows-x64-portable.zip",
    },
    Tool {
        id: "apiwiz",
        name: "ApiWiz",
        summary: "Compose HTTP requests and inspect API responses.",
        repo: Some("ApiWiz"),
        asset_pattern: "apiwiz-{version}-x86_64-pc-windows-msvc.zip",
    },
    Tool {
        id: "copywiz",
        name: "CopyWiz",
        summary: "Copy files and verify their contents.",
        repo: Some("CopyWiz"),
        asset_pattern: "copywiz-windows-x64.zip",
    },
    Tool {
        id: "watchwiz",
        name: "WatchWiz",
        summary: "Monitor filesystem events.",
        repo: Some("WatchWiz"),
        asset_pattern: "watchwiz-{version}-x86_64-pc-windows-msvc.zip",
    },
    Tool {
        id: "grepwiz",
        name: "GrepWiz",
        summary: "Search text and preview replacements.",
        repo: Some("GrepWiz"),
        asset_pattern: "grepwiz-{version}-x86_64-pc-windows-msvc.zip",
    },
    Tool {
        id: "hashwiz",
        name: "HashWiz",
        summary: "Hash files and find duplicates.",
        repo: Some("HashWiz"),
        asset_pattern: "hashwiz-{version}-x86_64-pc-windows-msvc.zip",
    },
    Tool {
        id: "benchwiz",
        name: "BenchWiz",
        summary: "Benchmark commands and file I/O.",
        repo: Some("BenchWiz"),
        asset_pattern: "benchwiz-{version}-x86_64-pc-windows-msvc.zip",
    },
    Tool {
        id: "mcpwiz",
        name: "McpWiz",
        summary: "Connect MCP clients to the Wiz tools and check their setup.",
        repo: Some("McpWiz"),
        asset_pattern: "mcpwiz-{version}-x86_64-pc-windows-msvc.zip",
    },
    Tool {
        id: "taskwiz",
        name: "TaskWiz",
        summary: "Monitor running processes and system resource usage.",
        repo: Some("TaskWiz"),
        asset_pattern: "taskwiz-{version}-x86_64-pc-windows-msvc.zip",
    },
];

#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub asset_name: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    state: String,
    size: u64,
    digest: Option<String>,
}

pub fn discover(tool: &Tool) -> Result<Release, String> {
    let repo = repository(tool)?;
    let url = format!("https://api.github.com/repos/{OWNER}/{repo}/releases/latest");
    let mut child = curl(&url, METADATA_LIMIT, 20)?
        .args(["--header", "Accept: application/vnd.github+json"])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not query the {} release ({error}).", tool.name))?;
    let mut bytes = Vec::new();
    let output = child
        .stdout
        .take()
        .ok_or("Could not read release metadata.")?;
    let read = output.take(METADATA_LIMIT + 1).read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > METADATA_LIMIT {
        let _ = child.kill();
        let _ = child.wait();
        return Err("The release metadata could not be read within its size limit.".into());
    }
    if !child.wait().is_ok_and(|status| status.success()) {
        return Err(format!(
            "GitHub could not provide the latest {} release.",
            tool.name
        ));
    }
    let metadata =
        serde_json::from_slice(&bytes).map_err(|_| "GitHub returned invalid release metadata.")?;
    select(tool, metadata)
}

fn select(tool: &Tool, metadata: GitHubRelease) -> Result<Release, String> {
    let GitHubRelease {
        tag_name,
        draft,
        prerelease,
        assets,
    } = metadata;
    if draft || prerelease {
        return Err("GitHub did not return a stable release.".into());
    }
    let asset_name = expected_asset(tool, &tag_name)?;
    let mut matches = assets.into_iter().filter(|asset| asset.name == asset_name);
    let asset = matches.next().ok_or_else(|| {
        format!(
            "{} has no supported Windows x64 ZIP in {tag_name}.",
            tool.name
        )
    })?;
    if matches.next().is_some() || asset.state != "uploaded" {
        return Err("GitHub returned ambiguous or incomplete Windows release assets.".into());
    }
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .ok_or("GitHub did not publish a SHA-256 digest for this archive.")?
        .to_ascii_lowercase();
    let release = Release {
        tag: tag_name,
        asset_name,
        url: asset.browser_download_url,
        sha256,
        size: asset.size,
    };
    validate_release(tool, &release)?;
    Ok(release)
}

pub(super) fn validate_release(tool: &Tool, release: &Release) -> Result<(), String> {
    let repo = repository(tool)?;
    let expected = expected_asset(tool, &release.tag)?;
    let expected_url = format!(
        "https://github.com/{OWNER}/{repo}/releases/download/{}/{expected}",
        release.tag
    );
    if release.asset_name != expected || release.url != expected_url {
        return Err("The selected release asset is outside the expected GitHub location.".into());
    }
    if release.sha256.len() != 64 || !release.sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("The release does not provide a valid SHA-256 digest.".into());
    }
    if !(1..=ARCHIVE_LIMIT).contains(&release.size) {
        return Err("The release archive size is outside the supported range.".into());
    }
    Ok(())
}

fn repository(tool: &Tool) -> Result<&'static str, String> {
    tool.repo
        .ok_or_else(|| format!("{} has no public release available.", tool.name))
}

fn expected_asset(tool: &Tool, tag: &str) -> Result<String, String> {
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let parts: Vec<_> = version.split('.').collect();
    if tag.len() > 32
        || parts.len() != 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return Err("The release tag is outside the supported stable version format.".into());
    }
    Ok(tool.asset_pattern.replace("{version}", version))
}

pub(super) fn curl(url: &str, limit: u64, seconds: u32) -> Result<Command, String> {
    let mut directory = [0; 260];
    let length = unsafe { GetSystemDirectoryW(directory.as_mut_ptr(), directory.len() as u32) };
    if length == 0 || length as usize >= directory.len() {
        return Err("Windows could not locate its system directory.".into());
    }
    let curl = PathBuf::from(std::ffi::OsString::from_wide(&directory[..length as usize]))
        .join("curl.exe");
    let mut command = Command::new(curl);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--globoff",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--tlsv1.2",
            "--connect-timeout",
            "10",
            "--max-time",
            &seconds.to_string(),
            "--max-filesize",
            &limit.to_string(),
            "--user-agent",
            "ShellWiz-Setup",
            "--url",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk_release() -> GitHubRelease {
        serde_json::from_value(serde_json::json!({
            "tag_name": "v0.1.0", "draft": false, "prerelease": false,
            "assets": [{
                "name": "diskwiz-0.1.0-x86_64-pc-windows-msvc.zip",
                "state": "uploaded", "size": 41,
                "browser_download_url": "https://github.com/BatchRouter/DiskWiz/releases/download/v0.1.0/diskwiz-0.1.0-x86_64-pc-windows-msvc.zip",
                "digest": format!("sha256:{}", "a".repeat(64)),
            },{
                "name": "diskwiz-0.1.0-arm64-pc-windows-msvc.zip",
                "state": "uploaded", "size": 40,
                "browser_download_url": "https://github.com/BatchRouter/DiskWiz/releases/download/v0.1.0/diskwiz-0.1.0-arm64-pc-windows-msvc.zip",
            }]
        })).unwrap()
    }

    #[test]
    fn selects_only_the_verified_windows_x64_asset() {
        assert_eq!(select(&TOOLS[0], disk_release()).unwrap().size, 41);
        let mut release = disk_release();
        release.assets.remove(0);
        assert!(select(&TOOLS[0], release).is_err());
    }

    #[test]
    fn taskwiz_resolves_its_stable_windows_archive() {
        let tool = TOOLS.iter().find(|tool| tool.id == "taskwiz").unwrap();
        let mut metadata = disk_release();
        metadata.assets[0].name = "taskwiz-0.1.0-x86_64-pc-windows-msvc.zip".into();
        metadata.assets[0].browser_download_url = format!(
            "https://github.com/BatchRouter/TaskWiz/releases/download/v0.1.0/{}",
            metadata.assets[0].name
        );
        let release = select(tool, metadata).unwrap();
        assert_eq!(release.tag, "v0.1.0");
        assert_eq!(release.sha256, "a".repeat(64));
    }

    #[test]
    fn rejects_missing_hash_prerelease_unexpected_url_and_unsafe_tag() {
        let mut release = disk_release();
        release.assets[0].digest = None;
        assert!(select(&TOOLS[0], release).is_err());
        let mut release = disk_release();
        release.prerelease = true;
        assert!(select(&TOOLS[0], release).is_err());
        let mut release = disk_release();
        release.assets[0].browser_download_url = "https://example.com/archive.zip".into();
        assert!(select(&TOOLS[0], release).is_err());
        assert!(expected_asset(&TOOLS[0], "../v0.1.0").is_err());
    }
}
