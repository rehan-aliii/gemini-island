//! Native Windows Bluetooth audio device battery reader (Zero PowerShell, ~0% idle CPU).
//!
//! Queries connected Bluetooth PnP devnodes (`BTHENUM` / `BTHLE` / `BTHLEDEVICE`)
//! via `CfgMgr32` (`CM_Get_Device_ID_ListW` + `CM_Get_DevNode_PropertyW`) for:
//! - `DEVPKEY_Bluetooth_Battery` (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}`, pid `2`)
//! - `DEVPKEY_Device_ContainerId` (`{8C7ED206-3F8A-4827-B3AB-AE9E1FAEFC6C}`, pid `2`)
//! - `DEVPKEY_Device_FriendlyName` / `DEVPKEY_Device_DeviceDesc`
//!
//! Matches strictly to the active default audio playback endpoint by ContainerId first,
//! then falls back to a normalized device-name match.

/// Cleans Windows Core Audio friendly names like `"Headphones (AirPods Pro Stereo)"`
/// or `"Headset (WH-1000XM5 Hands-Free AG Audio)"` into `"AirPods Pro"` / `"WH-1000XM5"`.
pub fn clean_device_name(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if s.is_empty() {
        return "Default Output".into();
    }

    // If formatted like "Headphones (AirPods Pro Stereo)", unwrap the parenthesized name.
    if let (Some(open), Some(close)) = (s.find('('), s.rfind(')')) {
        if close > open + 1 {
            let prefix = s[..open].trim().to_ascii_lowercase();
            if prefix.contains("headphone")
                || prefix.contains("headset")
                || prefix.contains("speaker")
                || prefix.contains("audio")
                || prefix.contains("earbud")
                || prefix.contains("airpod")
                || prefix.contains("bluetooth")
                || prefix.contains("hands-free")
                || prefix.is_empty()
            {
                s = s[open + 1..close].trim().to_string();
            }
        }
    }

    // Strip common Bluetooth profile/transport suffixes cleanly.
    const SUFFIXES: &[&str] = &[
        "hands-free ag audio",
        "hands-free audio",
        "hands-free",
        "ag audio",
        "stereo",
        "headset",
        "headphones",
        "avrcp transport",
        "a2dp snk",
        "a2dp",
        "bluetooth",
    ];
    loop {
        let lower = s.to_ascii_lowercase();
        let mut stripped = false;
        for suf in SUFFIXES {
            if lower.ends_with(suf) {
                let new_len = s.len() - suf.len();
                let candidate = s[..new_len].trim_end_matches(&[' ', '-', '_', '(', ')'][..]).trim();
                if !candidate.is_empty() {
                    s = candidate.to_string();
                    stripped = true;
                    break;
                }
            }
        }
        if !stripped {
            break;
        }
    }

    if s.is_empty() {
        raw.trim().to_string()
    } else {
        s
    }
}

fn normalize_for_match(raw: &str) -> String {
    clean_device_name(raw)
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone)]
pub struct BluetoothBatteryMatch {
    pub percent: u8,
    pub matched_by_container: bool,
}

pub fn query_battery_for_endpoint(
    endpoint_friendly_name: &str,
    endpoint_container_id: Option<&str>,
) -> Option<BluetoothBatteryMatch> {
    #[cfg(target_os = "windows")]
    {
        return win32::find_matching_battery(endpoint_friendly_name, endpoint_container_id);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (endpoint_friendly_name, endpoint_container_id);
        None
    }
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::core::GUID;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW, CM_Locate_DevNodeW,
        CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_LOCATE_DEVNODE_NORMAL,
        CR_SUCCESS,
    };
    use windows_sys::Win32::Foundation::DEVPROPKEY;

    type DevInst = u32;

    #[link(name = "cfgmgr32")]
    extern "system" {
        fn CM_Get_DevNode_PropertyW(
            dn_dev_inst: DevInst,
            property_key: *const DEVPROPKEY,
            property_type: *mut u32,
            property_buffer: *mut u8,
            property_buffer_size: *mut u32,
            ul_flags: u32,
        ) -> u32;
    }

    // DEVPKEY_Bluetooth_Battery: {104EA319-6EE2-4701-BD47-8DDBF425BBE5}, pid 2 (DEVPROP_TYPE_BYTE)
    const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
        fmtid: GUID {
            data1: 0x104EA319,
            data2: 0x6EE2,
            data3: 0x4701,
            data4: [0xBD, 0x47, 0x8D, 0xDB, 0xF4, 0x25, 0xBB, 0xE5],
        },
        pid: 2,
    };

    // DEVPKEY_Device_ContainerId: {8C7ED206-3F8A-4827-B3AB-AE9E1FAEFC6C}, pid 2 (DEVPROP_TYPE_GUID)
    const DEVPKEY_DEVICE_CONTAINER_ID: DEVPROPKEY = DEVPROPKEY {
        fmtid: GUID {
            data1: 0x8C7ED206,
            data2: 0x3F8A,
            data3: 0x4827,
            data4: [0xB3, 0xAB, 0xAE, 0x9E, 0x1F, 0xAE, 0xFC, 0x6C],
        },
        pid: 2,
    };

    // DEVPKEY_Device_FriendlyName: {A45C254E-DF1C-4EFD-8020-67D146A850E0}, pid 14
    const DEVPKEY_DEVICE_FRIENDLY_NAME: DEVPROPKEY = DEVPROPKEY {
        fmtid: GUID {
            data1: 0xA45C254E,
            data2: 0xDF1C,
            data3: 0x4EFD,
            data4: [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0],
        },
        pid: 14,
    };

    // DEVPKEY_Device_DeviceDesc: {A45C254E-DF1C-4EFD-8020-67D146A850E0}, pid 2
    const DEVPKEY_DEVICE_DESC: DEVPROPKEY = DEVPROPKEY {
        fmtid: GUID {
            data1: 0xA45C254E,
            data2: 0xDF1C,
            data3: 0x4EFD,
            data4: [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0],
        },
        pid: 2,
    };

    const DEVPROP_TYPE_BYTE: u32 = 0x00000003;
    const DEVPROP_TYPE_GUID: u32 = 0x0000000D;
    const DEVPROP_TYPE_STRING: u32 = 0x00000012;

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn format_guid(g: &GUID) -> String {
        format!(
            "{{{0:08x}-{1:04x}-{2:04x}-{3:02x}{4:02x}-{5:02x}{6:02x}{7:02x}{8:02x}{9:02x}{10:02x}}}",
            g.data1,
            g.data2,
            g.data3,
            g.data4[0],
            g.data4[1],
            g.data4[2],
            g.data4[3],
            g.data4[4],
            g.data4[5],
            g.data4[6],
            g.data4[7],
        )
    }

    unsafe fn get_battery_byte(devinst: DevInst) -> Option<u8> {
        let mut prop_type: u32 = 0;
        let mut buf: [u8; 4] = [0; 4];
        let mut size: u32 = buf.len() as u32;
        let cr = CM_Get_DevNode_PropertyW(
            devinst,
            &DEVPKEY_BLUETOOTH_BATTERY,
            &mut prop_type,
            buf.as_mut_ptr(),
            &mut size,
            0,
        );
        if cr == CR_SUCCESS && prop_type == DEVPROP_TYPE_BYTE && size >= 1 {
            let pct = buf[0];
            if pct <= 100 {
                return Some(pct);
            }
        }
        None
    }

    unsafe fn get_container_id(devinst: DevInst) -> Option<String> {
        let mut prop_type: u32 = 0;
        let mut guid = GUID {
            data1: 0,
            data2: 0,
            data3: 0,
            data4: [0; 8],
        };
        let mut size: u32 = std::mem::size_of::<GUID>() as u32;
        let cr = CM_Get_DevNode_PropertyW(
            devinst,
            &DEVPKEY_DEVICE_CONTAINER_ID,
            &mut prop_type,
            &mut guid as *mut GUID as *mut u8,
            &mut size,
            0,
        );
        if cr == CR_SUCCESS && prop_type == DEVPROP_TYPE_GUID && size as usize >= std::mem::size_of::<GUID>() {
            Some(format_guid(&guid))
        } else {
            None
        }
    }

    unsafe fn get_string_prop(devinst: DevInst, key: &DEVPROPKEY) -> Option<String> {
        let mut prop_type: u32 = 0;
        let mut buf = [0u16; 256];
        let mut size: u32 = (buf.len() * 2) as u32;
        let cr = CM_Get_DevNode_PropertyW(
            devinst,
            key,
            &mut prop_type,
            buf.as_mut_ptr() as *mut u8,
            &mut size,
            0,
        );
        if cr == CR_SUCCESS && prop_type == DEVPROP_TYPE_STRING && size >= 2 {
            let chars = (size as usize / 2).min(buf.len());
            let s = String::from_utf16_lossy(&buf[..chars]);
            let trimmed = s.trim_end_matches('\0').trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        None
    }

    unsafe fn list_present_ids_for_enumerator(enumerator: &str) -> Vec<Vec<u16>> {
        let filter = wide(enumerator);
        let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
        let mut list_len: u32 = 0;
        if CM_Get_Device_ID_List_SizeW(&mut list_len, filter.as_ptr(), flags) != CR_SUCCESS
            || list_len == 0
        {
            return Vec::new();
        }

        let mut buffer = vec![0u16; list_len as usize];
        if CM_Get_Device_ID_ListW(filter.as_ptr(), buffer.as_mut_ptr(), list_len, flags)
            != CR_SUCCESS
        {
            return Vec::new();
        }

        let mut ids = Vec::new();
        let mut start = 0;
        for (i, &ch) in buffer.iter().enumerate() {
            if ch == 0 {
                if i > start {
                    let mut entry = buffer[start..i].to_vec();
                    entry.push(0);
                    ids.push(entry);
                }
                start = i + 1;
            }
        }
        ids
    }

    pub fn find_matching_battery(
        endpoint_friendly_name: &str,
        endpoint_container_id: Option<&str>,
    ) -> Option<BluetoothBatteryMatch> {
        let target_container = endpoint_container_id.map(|s| s.to_ascii_lowercase());
        let target_norm = normalize_for_match(endpoint_friendly_name);
        let mut name_fallback: Option<u8> = None;

        // Check both Classic Bluetooth (BTHENUM) and Bluetooth LE (BTHLE / BTHLEDEVICE) enumerators.
        for enumerator in ["BTHENUM", "BTHLE", "BTHLEDEVICE"] {
            let ids = unsafe { list_present_ids_for_enumerator(enumerator) };
            for id_w in ids {
                unsafe {
                    let mut devinst: DevInst = 0;
                    if CM_Locate_DevNodeW(
                        &mut devinst,
                        id_w.as_ptr() as *mut u16,
                        CM_LOCATE_DEVNODE_NORMAL,
                    ) != CR_SUCCESS
                    {
                        continue;
                    }

                    let Some(battery_pct) = get_battery_byte(devinst) else {
                        continue;
                    };

                    // 1. Primary exact match: DEVPKEY_Device_ContainerId
                    if let Some(ref want_cid) = target_container {
                        if let Some(node_cid) = get_container_id(devinst) {
                            if node_cid.eq_ignore_ascii_case(want_cid) {
                                return Some(BluetoothBatteryMatch {
                                    percent: battery_pct,
                                    matched_by_container: true,
                                });
                            }
                        }
                    }

                    // 2. Fallback match: normalized friendly name / device description
                    if name_fallback.is_none() && !target_norm.is_empty() {
                        let candidate_name = get_string_prop(devinst, &DEVPKEY_DEVICE_FRIENDLY_NAME)
                            .or_else(|| get_string_prop(devinst, &DEVPKEY_DEVICE_DESC));
                        if let Some(cn) = candidate_name {
                            let cand_norm = normalize_for_match(&cn);
                            if !cand_norm.is_empty()
                                && (cand_norm == target_norm
                                    || target_norm.contains(&cand_norm)
                                    || cand_norm.contains(&target_norm))
                            {
                                name_fallback = Some(battery_pct);
                            }
                        }
                    }
                }
            }
        }

        name_fallback.map(|percent| BluetoothBatteryMatch {
            percent,
            matched_by_container: false,
        })
    }
}
