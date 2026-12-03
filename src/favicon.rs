//! Site icons: fetched once from the site itself and kept as PNG beside the settings.
//!
//! A short child process (`madar --site-icons`) downloads and decodes them, so a
//! broken or hostile image can only end that process. The wheel never waits for
//! the network: it reads the saved files, and a site without one shows a letter.

use crate::config::Config;
use std::collections::HashSet;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{HSTRING, Interface, PCWSTR, w};

/// First argument of the child; then the site addresses.
pub const CHILD: &str = "--site-icons";
/// The child finished; saved icons can be loaded.
pub const WM_SITE_ICONS: u32 = WM_APP + 17;
/// Saved side in pixels: enough for the wheel at 250%.
const SAVED: u32 = 128;
/// Largest page or image read, in bytes.
const LIMIT: usize = 1 << 20;
const TIMEOUT_MS: i32 = 5000;
/// Icon addresses tried per site, the fallback `/favicon.ico` included.
const TRIES: usize = 5;

pub fn dir() -> PathBuf {
    crate::settings_path().with_file_name("icons")
}

/// The file key of a site: its host in lowercase, without `www.`, a port's
/// colon as `_`. None when it cannot name a file.
pub fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?.to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let usable = !host.is_empty()
        && !host.starts_with('.')
        && host.chars().all(|c| c.is_alphanumeric() || "-._:".contains(c));
    usable.then(|| host.replace(':', "_"))
}

pub fn image(host: &str) -> PathBuf {
    dir().join(format!("{host}.png"))
}

/// Marks a site whose icon could not be had, so startup does not try again.
fn none(host: &str) -> PathBuf {
    dir().join(format!("{host}.none"))
}

/// The saved icon of a site, if there is one.
pub fn saved(url: &str) -> Option<String> {
    let path = image(&host(url)?);
    path.exists().then(|| path.to_string_lossy().into_owned())
}

/// A PNG this module saved, rather than a program.
pub fn is_image(path: &str) -> bool {
    let p = Path::new(path);
    p.extension().is_some_and(|e| e == "png") && p.parent() == Some(dir().as_path())
}

/// One address per site whose icon was neither saved nor given up on.
pub fn missing(c: &Config) -> Vec<String> {
    let mut seen = HashSet::new();
    (c.sites.iter())
        .filter(|s| {
            host(&s.url).is_some_and(|h| {
                !image(&h).exists() && !none(&h).exists() && seen.insert(h)
            })
        })
        .map(|s| s.url.clone())
        .collect()
}

/// Removes the icons and marks no site uses any more.
pub fn tidy(c: &Config) {
    let keep: HashSet<String> = c.sites.iter().filter_map(|s| host(&s.url)).collect();
    let Ok(entries) = fs::read_dir(dir()) else {
        return;
    };
    for e in entries.flatten() {
        if unused(&e.file_name().to_string_lossy(), &keep) {
            let _ = fs::remove_file(e.path());
        }
    }
}

fn unused(name: &str, keep: &HashSet<String>) -> bool {
    match name.rsplit_once('.') {
        Some((host, "png" | "none")) => !keep.contains(host),
        _ => false,
    }
}

/// Drops what is saved for a site, so that `fetch` tries it again.
pub fn forget(url: &str) {
    if let Some(h) = host(url) {
        let _ = fs::remove_file(image(&h));
        let _ = fs::remove_file(none(&h));
    }
}

/// Fetches the icons in a child process, then posts `WM_SITE_ICONS` to `hwnd`.
pub fn fetch(urls: Vec<String>, hwnd: HWND) {
    if urls.is_empty() {
        return;
    }
    let target = hwnd.0 as usize;
    std::thread::spawn(move || {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let _ = Command::new(exe)
            .arg(CHILD)
            .args(&urls)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let hwnd = HWND(target as *mut _);
        let _ = unsafe { PostMessageW(Some(hwnd), WM_SITE_ICONS, WPARAM(0), LPARAM(0)) };
    });
}

/// The child's work: saves `<host>.png`, or `<host>.none` when no icon could be had.
pub fn child(urls: impl Iterator<Item = String>) {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let _ = fs::create_dir_all(dir());
    for url in urls {
        let Some(h) = host(&url) else { continue };
        let (list, reached) = candidates(&url);
        let saved = list.iter().take(TRIES).any(|icon| save(icon, &h).is_some());
        // A site that did not answer (offline, down) is tried again next start.
        if !saved && reached {
            let _ = fs::write(none(&h), b"");
        }
    }
}

/// Icon addresses to try, best first: those the page declares, then `/favicon.ico`.
/// Also whether the page answered at all.
fn candidates(url: &str) -> (Vec<String>, bool) {
    let page = match url.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    };
    let answer = get(&page, false);
    let reached = answer.is_some();
    let (body, at) = answer.unwrap_or((Vec::new(), page));
    let html = String::from_utf8_lossy(&body);
    let mut list: Vec<String> = (links(&html).iter())
        .filter_map(|href| resolve(&at, href))
        .collect();
    list.extend(resolve(&at, "/favicon.ico"));
    let mut seen = HashSet::new();
    list.retain(|u| seen.insert(u.clone()));
    (list, reached)
}

/// The `href`s of a page's icon links, `apple-touch-icon` (180 px) first.
fn links(html: &str) -> Vec<String> {
    // ASCII lowercasing keeps every byte where it was.
    let lower = html.to_ascii_lowercase();
    let (mut touch, mut icons) = (Vec::new(), Vec::new());
    let mut from = 0;
    while let Some(i) = lower[from..].find("<link") {
        let start = from + i;
        let end = lower[start..].find('>').map_or(lower.len(), |e| start + e);
        let (tag, low) = (&html[start..end], &lower[start..end]);
        from = end;
        let (Some(rel), Some(href)) = (attr(tag, low, "rel"), attr(tag, low, "href")) else {
            continue;
        };
        let rel = rel.to_ascii_lowercase();
        if rel.contains("apple-touch-icon") {
            touch.push(href);
        } else if rel.split_ascii_whitespace().any(|r| r == "icon") {
            icons.push(href);
        }
    }
    touch.extend(icons);
    touch
}

/// The value of attribute `name` in a tag; `low` is the tag in lowercase.
fn attr(tag: &str, low: &str, name: &str) -> Option<String> {
    let mut from = 0;
    loop {
        let i = from + low[from..].find(name)?;
        from = i + name.len();
        let rest = low[from..].trim_start();
        if !low[..i].ends_with(|c: char| c.is_ascii_whitespace()) || !rest.starts_with('=') {
            continue;
        }
        let value = tag[tag.len() - rest.len() + 1..].trim_start();
        let value = match value.chars().next()? {
            q @ ('"' | '\'') => value[1..].split(q).next()?,
            _ => value.split(|c: char| c.is_ascii_whitespace()).next()?,
        };
        return Some(value.replace("&amp;", "&"));
    }
}

/// `href` as an https address, read against the page it was found on.
fn resolve(page: &str, href: &str) -> Option<String> {
    let href = href.trim();
    let origin_end = page.strip_prefix("https://")?.find('/').map_or(page.len(), |i| i + 8);
    let origin = &page[..origin_end];
    if href.is_empty() {
        return None;
    }
    if href.starts_with("https://") {
        return Some(href.to_string());
    }
    if let Some(rest) = href.strip_prefix("//") {
        return Some(format!("https://{rest}"));
    }
    // http:, data: and other schemes.
    if href.split('/').next().is_some_and(|s| s.contains(':')) {
        return None;
    }
    if href.starts_with('/') {
        return Some(format!("{origin}{href}"));
    }
    // shortcut: `../` is left in the path for the server to resolve; fine for icon links.
    let path = page[origin_end..].split(['?', '#']).next().unwrap_or("");
    let folder = &path[..path.rfind('/').map_or(0, |i| i + 1)];
    let folder = if folder.is_empty() { "/" } else { folder };
    Some(format!("{origin}{folder}{href}"))
}

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn open(h: *mut c_void) -> Option<Handle> {
    (!h.is_null()).then_some(Handle(h))
}

/// Body and final address of an https GET that answered 200. A page longer than
/// `LIMIT` is cut there (its icon links are near the top); an image is refused.
fn get(url: &str, whole: bool) -> Option<(Vec<u8>, String)> {
    let rest = url.strip_prefix("https://")?;
    let split = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(split);
    let path = path.split('#').next().unwrap_or("");
    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    let (server, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (authority, 443),
    };
    unsafe {
        let session = open(WinHttpOpen(
            w!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Madar"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        let t = TIMEOUT_MS;
        WinHttpSetTimeouts(session.0, t, t, t, t).ok()?;
        let connect = open(WinHttpConnect(session.0, &HSTRING::from(server), port, 0))?;
        let request = open(WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        // Redirects from https to http are refused by default.
        let redirects = 5u32.to_le_bytes();
        let option = WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS;
        WinHttpSetOption(Some(request.0), option, Some(&redirects)).ok()?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).ok()?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .ok()?;
        if status != 200 {
            return None;
        }
        let mut body = Vec::new();
        let mut buffer = vec![0u8; 16 * 1024];
        loop {
            let mut read = 0;
            let room = buffer.len() as u32;
            WinHttpReadData(request.0, buffer.as_mut_ptr().cast(), room, &mut read).ok()?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buffer[..read as usize]);
            if body.len() > LIMIT {
                if whole {
                    return None;
                }
                body.truncate(LIMIT);
                break;
            }
        }
        // The address after redirects, for relative links.
        let mut size = 0u32;
        let _ = WinHttpQueryOption(request.0, WINHTTP_OPTION_URL, None, &mut size);
        let mut wide = vec![0u16; size as usize / 2];
        let into = Some(wide.as_mut_ptr().cast());
        let at = match WinHttpQueryOption(request.0, WINHTTP_OPTION_URL, into, &mut size) {
            Ok(()) => String::from_utf16_lossy(&wide[..size as usize / 2]),
            Err(_) => url.to_string(),
        };
        Some((body, at.trim_end_matches('\0').to_string()))
    }
}

fn factory() -> Option<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok() }
}

/// The largest frame (an ICO holds several), scaled so its longer side is
/// `side` (never up unless `grow`), in `format`.
fn fit(
    f: &IWICImagingFactory,
    decoder: &IWICBitmapDecoder,
    side: u32,
    grow: bool,
    format: &windows::core::GUID,
) -> Option<IWICBitmapSource> {
    unsafe {
        let mut best = None;
        let mut area = 0;
        for i in 0..decoder.GetFrameCount().ok()? {
            let frame = decoder.GetFrame(i).ok()?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h).ok()?;
            if w as u64 * h as u64 > area {
                area = w as u64 * h as u64;
                best = Some((frame, w, h));
            }
        }
        let (frame, w, h) = best?;
        let long = w.max(h);
        let side = if grow { side } else { side.min(long) };
        // u64: a header can declare sizes whose product overflows u32.
        let scale = |n: u32| ((n as u64 * side as u64 / long as u64) as u32).max(1);
        let (nw, nh) = (scale(w), scale(h));
        let scaler = f.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(&frame, nw, nh, WICBitmapInterpolationModeHighQualityCubic)
            .ok()?;
        let converter = f.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &scaler,
                format,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        converter.cast().ok()
    }
}

/// Downloads one icon and saves it as `<host>.png`. The download itself is never kept.
fn save(url: &str, host: &str) -> Option<()> {
    let (bytes, _) = get(url, true)?;
    let part = dir().join(format!("{host}.tmp"));
    let written = unsafe {
        let f = factory()?;
        let stream = f.CreateStream().ok()?;
        stream.InitializeFromMemory(&bytes).ok()?;
        let options = WICDecodeMetadataCacheOnDemand;
        let decoder = f.CreateDecoderFromStream(&stream, std::ptr::null(), options).ok()?;
        let source = fit(&f, &decoder, SAVED, false, &GUID_WICPixelFormat32bppBGRA)?;
        write_png(&f, &source, &part)
    };
    let moved = written.and_then(|()| fs::rename(&part, image(host)).ok());
    if moved.is_none() {
        let _ = fs::remove_file(&part);
    }
    moved
}

fn write_png(f: &IWICImagingFactory, source: &IWICBitmapSource, path: &Path) -> Option<()> {
    unsafe {
        let out = f.CreateStream().ok()?;
        out.InitializeFromFilename(&HSTRING::from(path.to_string_lossy().as_ref()), GENERIC_WRITE.0)
            .ok()?;
        let encoder = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).ok()?;
        encoder.Initialize(&out, WICBitmapEncoderNoCache).ok()?;
        let (mut frame, mut bag) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut bag).ok()?;
        let frame = frame?;
        frame.Initialize(bag.as_ref()).ok()?;
        let (mut w, mut h) = (0, 0);
        source.GetSize(&mut w, &mut h).ok()?;
        frame.SetSize(w, h).ok()?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format).ok()?;
        frame.WriteSource(source, std::ptr::null()).ok()?;
        frame.Commit().ok()?;
        encoder.Commit().ok()
    }
}

/// A saved icon as premultiplied BGRA, its longer side `side`. Needs COM on this thread.
pub fn load(path: &str, side: u32) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let f = factory()?;
        let options = WICDecodeMetadataCacheOnDemand;
        let decoder = f
            .CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, options)
            .ok()?;
        let source = fit(&f, &decoder, side, true, &GUID_WICPixelFormat32bppPBGRA)?;
        let (mut w, mut h) = (0, 0);
        source.GetSize(&mut w, &mut h).ok()?;
        let mut pixels = vec![0; (w * h * 4) as usize];
        source.CopyPixels(std::ptr::null(), w * 4, &mut pixels).ok()?;
        Some((w, h, pixels))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert_eq!(host("https://www.YouTube.com/@x?a=1").as_deref(), Some("youtube.com"));
        assert_eq!(host("https://x.com").as_deref(), Some("x.com"));
        assert_eq!(host("http://me@intranet:8080/a").as_deref(), Some("intranet_8080"));
        assert_eq!(host("https://مثال.السعودية/").as_deref(), Some("مثال.السعودية"));
        for bad in ["youtube.com", "https://", "https://a\\b", "https://[::1]/", "https://../x"] {
            assert_eq!(host(bad), None, "{bad}");
        }
    }

    #[test]
    fn icon_links() {
        let html = r#"<head><LINK REL="icon" href="/f.ico"><link rel=stylesheet href=a.css>
            <link href='https://cdn.x/t.png?a=1&amp;b=2' rel="apple-touch-icon" sizes="180x180">
            <link rel="shortcut icon" href=//cdn.x/s.ico></head>"#;
        assert_eq!(
            links(html),
            ["https://cdn.x/t.png?a=1&b=2", "/f.ico", "//cdn.x/s.ico"]
        );
        assert!(links("<link href=x.ico>").is_empty());
        // `rel` inside another word is not the attribute.
        assert!(links(r#"<link data-rel="icon" href="x.ico">"#).is_empty());
    }

    #[test]
    fn addresses() {
        let page = "https://a.com/b/c.html?q";
        assert_eq!(resolve(page, "https://cdn/i.png").as_deref(), Some("https://cdn/i.png"));
        assert_eq!(resolve(page, "//cdn/i.png").as_deref(), Some("https://cdn/i.png"));
        assert_eq!(resolve(page, "/i.png").as_deref(), Some("https://a.com/i.png"));
        assert_eq!(resolve(page, "i.png").as_deref(), Some("https://a.com/b/i.png"));
        assert_eq!(resolve("https://a.com", "i.png").as_deref(), Some("https://a.com/i.png"));
        for bad in ["http://a.com/i.png", "data:image/png;base64,AA", ""] {
            assert_eq!(resolve(page, bad), None, "{bad}");
        }
        assert_eq!(resolve("http://a.com/", "/i.png"), None);
    }

    #[test]
    fn tidy_keeps_what_sites_use() {
        let keep: HashSet<String> = ["youtube.com".to_string()].into();
        assert!(!unused("youtube.com.png", &keep));
        assert!(unused("x.com.png", &keep));
        assert!(unused("x.com.none", &keep));
        assert!(!unused("x.com.tmp", &keep));
        assert!(!unused("readme", &keep));
    }
}
