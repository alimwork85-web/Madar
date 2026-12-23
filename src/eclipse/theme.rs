//! Windows Dark/Light mode + synchronized desktop wallpaper switcher.
//!
//! Reads and writes `AppsUseLightTheme` & `SystemUsesLightTheme` under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`,
//! broadcasts `WM_SETTINGCHANGE` ("ImmersiveColorSet") for immediate refresh,
//! and updates the desktop wallpaper via `SystemParametersInfoW`.

use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const PERSONALIZE_KEY: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const APPS_LIGHT: PCWSTR = w!("AppsUseLightTheme");
const SYSTEM_LIGHT: PCWSTR = w!("SystemUsesLightTheme");

/// Returns `true` if Windows is currently using Light mode for apps.
pub fn is_light() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PERSONALIZE_KEY, Some(0), KEY_READ, &mut hkey).is_err()
        {
            return false;
        }
        let mut val: u32 = 0;
        let mut size = size_of::<u32>() as u32;
        let res = RegQueryValueExW(
            hkey,
            APPS_LIGHT,
            None,
            None,
            Some((&raw mut val).cast()),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        res.is_ok() && val != 0
    }
}

/// Switches Windows Dark/Light mode and updates the desktop wallpaper.
/// Safe to call from a worker thread so UI animations never stall.
pub fn apply(light: bool, dark_wallpaper: Option<&str>, light_wallpaper: Option<&str>) {
    // Tests must not change the theme of the PC they run on.
    if cfg!(test) {
        return;
    }
    let _ = set_os_theme(light);
    if let Some(path) = resolve_wallpaper(light, dark_wallpaper, light_wallpaper) {
        let _ = set_wallpaper(&path);
    }
}

fn set_os_theme(light: bool) -> Result<(), String> {
    let val: u32 = if light { 1 } else { 0 };
    let bytes = val.to_le_bytes();
    unsafe {
        let mut hkey = HKEY::default();
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PERSONALIZE_KEY,
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
        .ok()
        .map_err(|e| format!("open personalize key: {e}"))?;

        let r1 = RegSetValueExW(hkey, APPS_LIGHT, Some(0), REG_DWORD, Some(&bytes)).ok();
        let r2 = RegSetValueExW(hkey, SYSTEM_LIGHT, Some(0), REG_DWORD, Some(&bytes)).ok();
        let _ = RegCloseKey(hkey);
        r1.map_err(|e| format!("set AppsUseLightTheme: {e}"))?;
        r2.map_err(|e| format!("set SystemUsesLightTheme: {e}"))?;

        let param = w!("ImmersiveColorSet");
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(param.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            500,
            None,
        );
    }
    Ok(())
}

fn resolve_wallpaper(
    light: bool,
    dark_wallpaper: Option<&str>,
    light_wallpaper: Option<&str>,
) -> Option<PathBuf> {
    let chosen = if light { light_wallpaper } else { dark_wallpaper };
    let p = chosen?.trim();
    if p.is_empty() {
        return None;
    }
    let path = PathBuf::from(p);
    path.is_file().then_some(path)
}

fn set_wallpaper(path: &Path) -> Result<(), String> {
    let wide = HSTRING::from(path.to_string_lossy().as_ref());
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_ptr() as *mut _),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
        .map_err(|e| format!("set wallpaper: {e}"))
    }
}

/// Evaluates the procedural warm-bronze (dark) or champagne-pearl (light) silk
/// surface at normalized coordinates `u, v in [0, 1]`. Returns `(r, g, b)` in `[0, 1]`.
#[inline]
pub fn sample_silk(u: f32, v: f32, light: bool) -> (f32, f32, f32) {
    // Diagonal coordinates aligned with the sweeping ribbons in the video.
    let d1 = (u * 0.78 - v * 0.62) + 0.14 * (v * 3.8 - 0.6).sin();
    let d2 = (u * 0.52 + v * 0.85) - 0.16 * (u * 3.2 + 0.4).cos();

    // Primary luminous ribbon sweeping from top-left to lower-right.
    let ribbon1 = (-((d1 + 0.04) / 0.13).powi(2)).exp();
    let crest1 = (-((d1 + 0.055) / 0.028).powi(2)).exp();

    // Secondary curving ribbon in the lower-right / upper-right fold.
    let ribbon2 = (-((d2 - 0.96) / 0.16).powi(2)).exp();
    let crest2 = (-((d2 - 0.945) / 0.032).powi(2)).exp();

    // Soft broad satin fold across the middle.
    let fold = 0.5 + 0.5 * ((u * 2.4 - v * 2.1 + 0.45 * (u * 1.9 + v * 1.5).sin())).sin();

    // Ultra-fine brushed silk sheen (smooth satin, no visible stripes).
    let grain_phase = (u * 520.0 - v * 410.0) + 12.0 * (u * 2.5 + v * 2.1).sin();
    let grain = 0.5 + 0.5 * grain_phase.sin();
    let micro = (grain - 0.5) * 0.008;

    // Gentle edge vignette.
    let cx = u - 0.5;
    let cy = v - 0.5;
    let vig = (1.0 - 0.45 * (cx * cx + cy * cy)).clamp(0.65, 1.0);

    if !light {
        // Dark mode: obsidian-bronze silk with warm champagne-gold light ribbons.
        let mut r = 0.055 + 0.13 * fold + 0.28 * ribbon1 + 0.19 * ribbon2 + 0.34 * crest1 + 0.22 * crest2;
        let mut g = 0.043 + 0.098 * fold + 0.22 * ribbon1 + 0.15 * ribbon2 + 0.28 * crest1 + 0.18 * crest2;
        let mut b = 0.034 + 0.072 * fold + 0.16 * ribbon1 + 0.11 * ribbon2 + 0.21 * crest1 + 0.14 * crest2;
        r = (r + micro * 1.15) * vig;
        g = (g + micro * 0.95) * vig;
        b = (b + micro * 0.78) * vig;
        (r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0))
    } else {
        // Light mode: warm champagne / pearl silk with luminous white-gold crests.
        let base_r = 0.76 + 0.11 * fold + 0.10 * ribbon1 + 0.07 * ribbon2 + 0.08 * crest1 + 0.06 * crest2;
        let base_g = 0.715 + 0.115 * fold + 0.105 * ribbon1 + 0.075 * ribbon2 + 0.085 * crest1 + 0.065 * crest2;
        let base_b = 0.665 + 0.12 * fold + 0.11 * ribbon1 + 0.08 * ribbon2 + 0.095 * crest1 + 0.07 * crest2;
        let shade = 0.88 + 0.12 * vig;
        let r = (base_r + micro * 0.7) * shade;
        let g = (base_g + micro * 0.65) * shade;
        let b = (base_b + micro * 0.6) * shade;
        (r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silk_dark_is_darker_than_light() {
        let (dr, dg, db) = sample_silk(0.5, 0.5, false);
        let (lr, lg, lb) = sample_silk(0.5, 0.5, true);
        assert!(dr + dg + db < lr + lg + lb);
    }

    #[test]
    fn resolve_wallpaper_is_none_by_default() {
        assert_eq!(resolve_wallpaper(false, None, None), None);
        assert_eq!(resolve_wallpaper(true, Some(""), Some("  ")), None);
    }
}
