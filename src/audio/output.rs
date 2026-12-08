//! Output devices, and changing the default one.
//!
//! Windows documents no way to change it. The undocumented call runs in a
//! child process (`madar --output`), so a Windows update that changes it cannot
//! take the wheel down, and the answer is trusted only after reading it back.

use std::ffi::c_void;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::{IKsControl, KSIDENTIFIER, KSPROPERTY_TYPE_GET};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, Result};

/// First argument of the child; then the device id.
pub const CHILD: &str = "--output";
const CHILD_TIME: Duration = Duration::from_secs(5);
/// The new default can show up a moment after the call.
const SETTLE_TIME: Duration = Duration::from_millis(500);
const POLL: Duration = Duration::from_millis(20);
/// PKEY_Device_FriendlyName.
const NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
/// PKEY_DeviceInterface_FriendlyName.
const IFACE_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822),
    pid: 2,
};
/// DEVPKEY_Device_Parent.
const PARENT: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x4340a6c5_93fa_4706_972c_7b648008a5a7),
    pid: 8,
};
/// Alternate parent property exposed on audio endpoint property stores.
const PARENT_ALT: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29),
    pid: 10,
};
/// KSPROPSETID_BtAudio.
const BT_AUDIO: GUID = GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);
/// KSPROPERTY_ONESHOT_RECONNECT.
const ONESHOT_RECONNECT: u32 = 0;

#[derive(Clone, Debug, PartialEq)]
pub struct Headset {
    pub id: String,
    pub name: String,
    pub connected: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub current: bool,
}

/// The connected output devices, by name.
pub fn list(devices: &IMMDeviceEnumerator) -> Result<Vec<Device>> {
    let current = default(devices).unwrap_or_default();
    let mut all = Vec::new();
    unsafe {
        let found = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..found.GetCount()? {
            // A device can leave meanwhile; the others still show.
            let Ok((id, name)) = found.Item(i).and_then(|d| Ok((id(&d)?, name(&d)?))) else {
                continue;
            };
            all.push(Device {
                current: id == current,
                id,
                name,
            });
        }
    }
    all.sort_by_cached_key(|d| (d.name.to_lowercase(), d.id.clone()));
    Ok(all)
}

fn default(devices: &IMMDeviceEnumerator) -> Result<String> {
    id(&unsafe { devices.GetDefaultAudioEndpoint(eRender, eMultimedia) }?)
}

fn id(device: &IMMDevice) -> Result<String> {
    unsafe {
        let text = device.GetId()?;
        let id = text.to_string();
        CoTaskMemFree(Some(text.0 as *const c_void));
        Ok(id?)
    }
}

fn name(device: &IMMDevice) -> Result<String> {
    let value = unsafe { device.OpenPropertyStore(STGM_READ)?.GetValue(&NAME)? };
    Ok(value.to_string())
}

fn prop_string(device: &IMMDevice, key: &PROPERTYKEY) -> Option<String> {
    let value = unsafe { device.OpenPropertyStore(STGM_READ).ok()?.GetValue(key).ok()? };
    let text = value.to_string();
    (!text.trim().is_empty()).then_some(text)
}

fn is_bt_audio_id(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.contains("bthenum\\{0000110b-")
        || lower.contains("bthenum#{0000110b-")
        || lower.contains("bthledevice\\")
        || lower.contains("bthledevice#")
}

fn clean_headset_name(iface: &str, friendly: &str) -> String {
    let iface = iface.trim();
    if !iface.is_empty() {
        return iface.to_string();
    }
    if let Some((_, rest)) = friendly.split_once('(')
        && let Some((inner, _)) = rest.rsplit_once(')')
    {
        let inner = inner.trim();
        if !inner.is_empty() {
            return inner.to_string();
        }
    }
    friendly.trim().to_string()
}

fn filter_device_id(device: &IMMDevice) -> Result<String> {
    unsafe {
        let topo: IDeviceTopology = device.Activate(CLSCTX_ALL, None)?;
        let connector = topo.GetConnector(0)?;
        let connected = connector.GetConnectedTo()?;
        let part: IPart = connected.cast()?;
        let filter_topo = part.GetTopologyObject()?;
        let raw = filter_topo.GetDeviceId()?;
        let text = raw.to_string();
        CoTaskMemFree(Some(raw.0 as *const c_void));
        Ok(text?)
    }
}

fn is_bt_headset(device: &IMMDevice) -> bool {
    prop_string(device, &PARENT).is_some_and(|s| is_bt_audio_id(&s))
        || prop_string(device, &PARENT_ALT).is_some_and(|s| is_bt_audio_id(&s))
        || filter_device_id(device).is_ok_and(|s| is_bt_audio_id(&s))
}

/// Finds a paired Bluetooth stereo headset (active first, then unplugged or not present).
pub fn find_headset(devices: &IMMDeviceEnumerator) -> Option<Headset> {
    let mask = DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0 | DEVICE_STATE_NOTPRESENT.0);
    let found = unsafe { devices.EnumAudioEndpoints(eRender, mask).ok()? };
    let count = unsafe { found.GetCount().ok()? };
    let mut candidates = Vec::new();
    for i in 0..count {
        let Ok(d) = (unsafe { found.Item(i) }) else {
            continue;
        };
        if !is_bt_headset(&d) {
            continue;
        }
        let Ok(dev_id) = id(&d) else {
            continue;
        };
        let state = unsafe { d.GetState().unwrap_or_default() };
        let rank = match state {
            DEVICE_STATE_ACTIVE => 0u8,
            DEVICE_STATE_UNPLUGGED => 1,
            _ => 2,
        };
        let iface = prop_string(&d, &IFACE_NAME).unwrap_or_default();
        let friendly = prop_string(&d, &NAME).unwrap_or_default();
        let label = clean_headset_name(&iface, &friendly);
        candidates.push((
            rank,
            Headset {
                id: dev_id,
                name: if label.is_empty() {
                    "Bluetooth".to_string()
                } else {
                    label
                },
                connected: state == DEVICE_STATE_ACTIVE,
            },
        ));
    }
    candidates.sort_by_cached_key(|(rank, h)| (*rank, h.name.to_lowercase(), h.id.clone()));
    candidates.into_iter().next().map(|(_, h)| h)
}

/// Triggers `KSPROPERTY_ONESHOT_RECONNECT` on `target_id` or the auto-detected Bluetooth headset.
pub fn reconnect_headset(devices: &IMMDeviceEnumerator, target_id: Option<&str>) -> Option<String> {
    let (dev_id, device) = if let Some(tid) = target_id {
        let d = unsafe { devices.GetDevice(&HSTRING::from(tid)).ok() };
        match d {
            Some(d) => (tid.to_string(), d),
            None => {
                let h = find_headset(devices)?;
                let d = unsafe { devices.GetDevice(&HSTRING::from(&h.id)).ok()? };
                (h.id, d)
            }
        }
    } else {
        let h = find_headset(devices)?;
        let d = unsafe { devices.GetDevice(&HSTRING::from(&h.id)).ok()? };
        (h.id, d)
    };
    let state = unsafe { device.GetState().ok()? };
    if state == DEVICE_STATE_ACTIVE {
        return Some(dev_id);
    }
    let fid = filter_device_id(&device).ok()?;
    let filter_dev = unsafe { devices.GetDevice(&HSTRING::from(&fid)).ok()? };
    let control: IKsControl = unsafe { filter_dev.Activate(CLSCTX_ALL, None).ok()? };
    let mut prop = KSIDENTIFIER::default();
    prop.Anonymous.Anonymous.Set = BT_AUDIO;
    prop.Anonymous.Anonymous.Id = ONESHOT_RECONNECT;
    prop.Anonymous.Anonymous.Flags = KSPROPERTY_TYPE_GET;
    let mut returned = 0u32;
    let ok = unsafe {
        control
            .KsProperty(
                &prop,
                size_of::<KSIDENTIFIER>() as u32,
                std::ptr::null_mut(),
                0,
                &mut returned,
            )
            .is_ok()
    };
    ok.then_some(dev_id)
}

pub fn is_active(devices: &IMMDeviceEnumerator, id: &str) -> bool {
    unsafe {
        devices
            .GetDevice(&HSTRING::from(id))
            .and_then(|d| d.GetState())
            .is_ok_and(|s| s == DEVICE_STATE_ACTIVE)
    }
}

/// Makes a device the default. True only when Windows confirms it.
pub fn choose(devices: &IMMDeviceEnumerator, id: &str) -> bool {
    if !run_child(id).unwrap_or(false) {
        return false;
    }
    let end = Instant::now() + SETTLE_TIME;
    loop {
        if default(devices).is_ok_and(|d| d == id) {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(POLL);
    }
}

fn run_child(id: &str) -> std::io::Result<bool> {
    let mut child = Command::new(std::env::current_exe()?)
        .args([CHILD, id])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let end = Instant::now() + CHILD_TIME;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.success());
        }
        if Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(false);
        }
        std::thread::sleep(POLL);
    }
}

/// The child's work. The calls device is left alone.
pub fn child(id: Option<String>) -> Result<()> {
    let id = HSTRING::from(id.unwrap_or_default());
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let policy: PolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
        for role in [eConsole, eMultimedia] {
            let set = policy.vtable().set_default;
            set(policy.as_raw(), PCWSTR(id.as_ptr()), role).ok()?;
        }
    }
    Ok(())
}

// Class, interface id and method order as listed by com-policy-config (MIT, sidit77).
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[repr(transparent)]
#[derive(Clone)]
struct PolicyConfig(IUnknown);

unsafe impl Interface for PolicyConfig {
    type Vtable = PolicyVtable;
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}

#[repr(C)]
struct PolicyVtable {
    base: IUnknown_Vtbl,
    /// Ten methods this program never calls.
    skipped: [usize; 10],
    set_default: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_default_is_the_eleventh_method() {
        let word = size_of::<usize>();
        assert_eq!(std::mem::offset_of!(PolicyVtable, set_default), 13 * word);
    }

    #[test]
    fn bt_audio_id_matching() {
        assert!(is_bt_audio_id(
            r"BTHENUM\{0000110b-0000-1000-8000-00805f9b34fb}_VID&00010075_PID&a013\9&3657c481&0&78C11D77B17C_C00000000"
        ));
        assert!(is_bt_audio_id(
            r"\\?\BTHLEDEVICE#Foo#{guid}"
        ));
        assert!(!is_bt_audio_id(r"BTHHFENUM\BTHHFPAUDIO\A&1DAA0B92&1&97"));
        assert!(!is_bt_audio_id(r"HDAUDIO\FUNC_01&VEN_14F1&DEV_1F87"));
    }

    #[test]
    fn headset_name_cleaning() {
        assert_eq!(
            clean_headset_name("Ali's Buds4 Pro", "Headphones (Ali's Buds4 Pro)"),
            "Ali's Buds4 Pro"
        );
        assert_eq!(
            clean_headset_name("", "Headphones (Ali's Buds4 Pro)"),
            "Ali's Buds4 Pro"
        );
        assert_eq!(clean_headset_name("", "  WH-1000XM5 "), "WH-1000XM5");
    }
}
