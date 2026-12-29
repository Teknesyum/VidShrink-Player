use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use sha2::{Digest, Sha256};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use vidshrink_core::setup::identity::REPOSITORY;
use vidshrink_core::setup::paths::same_text;
use vidshrink_core::setup::pins::{Pin, PinnedFile, VULKAN, VULKAN_LICENSE};
use vidshrink_core::setup::{Texts, paths};
use vidshrink_update::hash_file;
use zip::ZipArchive;

use crate::host::Log;
use crate::remote::RemoteFile;
use crate::{Result, SetupError};

const TIMEOUT: Duration = Duration::from_secs(60);
const TRIES: u32 = 3;
const RETRY_DELAY: Duration = Duration::from_millis(500);

pub struct Fetcher<'a> {
    pub agent: Agent,
    pub texts: Texts,
    pub log: &'a Log,
    pub work: &'a Path,
    pub offline: Option<&'a Path>,
    pub cancelled: AtomicBool,
}

struct Cancellable<'a, R>(R, &'a AtomicBool);

impl<R: Read> Read for Cancellable<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.1.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        self.0.read(buffer)
    }
}

#[derive(Debug)]
pub struct Tool {
    pub path: PathBuf,
    pub reused: bool,
}

pub fn agent(https_only: bool) -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .user_agent("VidShrink-Setup")
        .https_only(https_only)
        .http_status_as_error(false)
        .tls_config(tls)
        .timeout_resolve(Some(TIMEOUT))
        .timeout_connect(Some(TIMEOUT))
        .timeout_recv_response(Some(TIMEOUT))
        .timeout_per_read(Some(TIMEOUT))
        .build()
        .new_agent()
}

pub fn latest_tag(agent: &Agent, page: &str, texts: Texts) -> Result<String> {
    let response = agent
        .get(page)
        .config()
        .max_redirects(0)
        .max_redirects_will_error(false)
        .build()
        .call()?;
    let Some(location) = response
        .headers()
        .get("Location")
        .and_then(|value| value.to_str().ok())
    else {
        let status = response.status().as_u16();
        return Err(texts.with("setup.release.not-found", &[&status]).into());
    };
    tag_of(location).ok_or_else(|| {
        texts
            .with("setup.release.tag-unreadable", &[&location])
            .into()
    })
}

pub fn tag_of(location: &str) -> Option<String> {
    let (_, tag) = location.split_once("/releases/tag/")?;
    let tag = tag.split(['/', '?', '#']).next()?;
    let mut bytes = Vec::with_capacity(tag.len());
    let mut rest = tag.as_bytes();
    while let [first, tail @ ..] = rest {
        let escaped = (*first == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .filter(|digits| digits.iter().all(u8::is_ascii_hexdigit))
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        bytes.push(escaped.unwrap_or(*first));
        rest = if escaped.is_some() { &tail[2..] } else { tail };
    }
    String::from_utf8(bytes)
        .ok()
        .filter(|tag| !tag.trim().is_empty())
}

pub fn asset_url(tag: &str, asset: &str) -> String {
    format!("https://github.com/{REPOSITORY}/releases/download/{tag}/{asset}")
}

fn copy_hashed(reader: &mut dyn Read, target: &Path) -> io::Result<String> {
    let mut output = File::create(target)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 17];
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        hasher.update(&buffer[..count]);
        output.write_all(&buffer[..count])?;
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

impl Fetcher<'_> {
    fn mismatch(&self, name: &str, expected: &str, actual: &str) -> SetupError {
        self.texts
            .with("setup.checksum.mismatch", &[&name, &expected, &actual])
            .into()
    }

    fn verify(&self, name: &str, expected: &str, actual: &str) -> Result<()> {
        if same_text(expected, actual) {
            return Ok(());
        }
        Err(self.mismatch(name, expected, actual))
    }

    fn failed(&self, status: u16, url: &str) -> SetupError {
        self.texts
            .with("setup.download.failed", &[&status, &url])
            .into()
    }

    pub fn download(&self, url: &str, target: &Path) -> Result<Option<String>> {
        let mut tries = 1;
        loop {
            match self.download_once(url, target) {
                Err(SetupError::Http(_) | SetupError::Io(_))
                    if tries < TRIES && !self.cancelled.load(Ordering::Relaxed) =>
                {
                    thread::sleep(RETRY_DELAY * tries);
                    tries += 1;
                }
                result => return result,
            }
        }
    }

    fn download_once(&self, url: &str, target: &Path) -> Result<Option<String>> {
        let response = self.agent.get(url).call()?;
        match response.status().as_u16() {
            200 => {}
            404 => return Ok(None),
            status => return Err(self.failed(status, url)),
        }
        let body = response.into_body();
        let length = body.content_length();
        let hash = copy_hashed(
            &mut Cancellable(body.into_reader(), &self.cancelled),
            target,
        )?;
        if length.is_some_and(|n| fs::metadata(target).is_ok_and(|m| m.len() != n)) {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
        }
        Ok(Some(hash))
    }

    pub fn asset(
        &self,
        source: Option<&Path>,
        tag: &str,
        asset: &str,
    ) -> Result<(PathBuf, String)> {
        let target = self.work.join(asset);
        let Some(source) = source else {
            let hash = self
                .download(&asset_url(tag, asset), &target)?
                .ok_or_else(|| {
                    self.texts
                        .with("setup.asset.missing-launcher", &[&tag, &asset])
                })?;
            return Ok((target, hash));
        };
        let local = source.join(asset);
        if !local.is_file() {
            return Err(self
                .texts
                .with("setup.asset.missing", &[&tag, &asset])
                .into());
        }
        let hash = copy_hashed(&mut File::open(local)?, &target)?;
        Ok((target, hash))
    }

    fn take_offline(&self, folder: &str, file: &PinnedFile) -> Result<Option<PathBuf>> {
        let Some(tools) = self.offline else {
            return Ok(None);
        };
        let source = tools.join(folder).join(file.name);
        if !source.is_file() {
            (self.log)(
                &self
                    .texts
                    .with("setup.offline.missing", &[&source.display()]),
            );
            return Ok(None);
        }
        let target = self.work.join(file.name);
        let actual = copy_hashed(&mut File::open(&source)?, &target)?;
        if same_text(&actual, file.sha256) {
            return Ok(Some(target));
        }
        (self.log)(&self.texts.with(
            "setup.offline.mismatch",
            &[&file.name, &file.sha256, &actual],
        ));
        fs::remove_file(&target)?;
        Ok(None)
    }

    pub fn library(&self, pin: &Pin, installed: &Path) -> Result<Tool> {
        let file = &pin.files[0];
        let existing = installed.join(file.name);
        if existing.is_file() && hash_file(&existing).is_ok_and(|h| same_text(&h, file.sha256)) {
            return Ok(Tool {
                path: existing,
                reused: true,
            });
        }
        if let Some(path) = self.take_offline("libmpv", file)? {
            if file.name == VULKAN
                && let Some(tools) = self.offline
            {
                let license = tools.join("libmpv").join(VULKAN_LICENSE);
                if license.is_file() {
                    fs::copy(license, self.work.join(VULKAN_LICENSE))?;
                }
            }
            return Ok(Tool {
                path,
                reused: false,
            });
        }
        let archive = self.work.join(format!("{}.zip", file.name));
        let actual = self.download(pin.url, &archive)?.ok_or_else(|| {
            self.texts
                .with("setup.libmpv.all-sources-failed", &[&pin.url])
        })?;
        if let Some(expected) = pin.archive_sha256 {
            self.verify(
                paths::file_name(&pin.url.replace('/', "\\")),
                expected,
                &actual,
            )?;
        }
        let mut zip = ZipArchive::new(File::open(&archive)?)?;
        let target = self.work.join(file.name);
        if !extract_named(&mut zip, file.name, &target)? {
            return Err(self
                .texts
                .with("setup.libmpv.not-in-archive", &[&file.name])
                .into());
        }
        if file.name == VULKAN {
            extract_named(&mut zip, VULKAN_LICENSE, &self.work.join(VULKAN_LICENSE))?;
        }
        self.verify(file.name, file.sha256, &hash_file(&target)?)?;
        Ok(Tool {
            path: target,
            reused: false,
        })
    }

    pub fn ffmpeg(&self, pin: &Pin) -> Result<Vec<PathBuf>> {
        if self.offline.is_some() {
            let mut found = Vec::new();
            for file in pin.files {
                found.extend(self.take_offline("ffmpeg", file)?);
            }
            if found.len() == pin.files.len() {
                return Ok(found);
            }
        }
        thread::scope(|scope| {
            let workers: Vec<_> = pin
                .files
                .iter()
                .map(|file| scope.spawn(move || self.remote_entry(pin.url, file)))
                .collect();
            workers.into_iter().map(join).collect()
        })
    }

    fn remote_entry(&self, url: &str, file: &PinnedFile) -> Result<PathBuf> {
        let remote = RemoteFile::open(&self.agent, url, |status| self.failed(status, url))?;
        let mut zip = ZipArchive::new(remote)?;
        let target = self.work.join(file.name);
        let entry = zip.by_name(file.entry)?;
        let actual = copy_hashed(&mut Cancellable(entry, &self.cancelled), &target)?;
        self.verify(file.name, file.sha256, &actual)?;
        Ok(target)
    }
}

pub(crate) fn join<T>(worker: thread::ScopedJoinHandle<'_, T>) -> T {
    worker
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn extract_named(zip: &mut ZipArchive<File>, name: &str, target: &Path) -> Result<bool> {
    let index = (0..zip.len()).find(|&index| {
        zip.name_for_index(index)
            .and_then(|entry| entry.ok())
            .is_some_and(|entry| {
                entry
                    .rsplit(['/', '\\'])
                    .next()
                    .is_some_and(|entry| same_text(entry, name))
            })
    });
    let Some(index) = index else {
        return Ok(false);
    };
    io::copy(&mut zip.by_index(index)?, &mut File::create(target)?)?;
    Ok(true)
}

pub fn extract_all(archive: &Path, folder: &Path) -> Result<()> {
    let mut zip = ZipArchive::new(File::open(archive)?)?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let name = entry.enclosed_name().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                archive.to_string_lossy().into_owned(),
            )
        })?;
        let target = folder.join(name);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        io::copy(&mut entry, &mut File::create(&target)?)?;
    }
    Ok(())
}
