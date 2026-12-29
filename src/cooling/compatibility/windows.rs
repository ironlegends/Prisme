//! Identités Windows par le BIOS, DXGI et Plug-and-Play, sans ouvrir de périphérique USB.
use super::Device;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_REMOTE, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_ERROR_NOT_FOUND,
    IDXGIFactory1,
};
use windows_sys::{Win32::Devices::DeviceAndDriverInstallation::*, core::w};
use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};

pub(super) fn board() -> Option<String> {
    let bios = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\BIOS")
        .ok()?;
    let vendor: String = bios.get_value("BaseBoardManufacturer").ok()?;
    let product: String = bios.get_value("BaseBoardProduct").ok()?;
    let brand = match vendor.trim().to_ascii_lowercase().as_str() {
        "asustek computer inc." => "ASUS",
        "gigabyte technology co., ltd." => "Gigabyte",
        "micro-star international co., ltd." => "MSI",
        "biostar group" => "BIOSTAR",
        _ => vendor.trim(),
    };
    Some(format!("{brand} {}", product.trim()))
}

pub(super) fn gpus(devices: &mut Vec<Device>) -> bool {
    // SAFETY: DXGI fournit les descripteurs à partir d’une fabrique valide, sans créer de contexte.
    unsafe {
        let Ok(factory): Result<IDXGIFactory1, _> = CreateDXGIFactory1() else {
            return false;
        };
        for i in 0..16 {
            let adapter = match factory.EnumAdapters1(i) {
                Ok(a) => a,
                Err(e) => return e.code() == DXGI_ERROR_NOT_FOUND && factory.IsCurrent().as_bool(),
            };
            let Ok(desc) = adapter.GetDesc1() else {
                return false;
            };
            if desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 | DXGI_ADAPTER_FLAG_REMOTE.0) as u32 != 0
            {
                continue;
            }
            let name = String::from_utf16_lossy(&desc.Description);
            if let Some(d) = Device::new(name.trim_end_matches('\0'))
                && d.kind == "gpu"
                && matches!(
                    (desc.VendorId, d.model.split_once(' ').map(|p| p.0)),
                    (0x10de, Some("NVIDIA")) | (0x1002, Some("AMD"))
                )
            {
                devices.push(d);
            }
        }
    }
    false
}

pub(super) fn usb(devices: &mut Vec<Device>) -> bool {
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut len = 0;
    // SAFETY: même filtre et même unité (u16) pour la taille et le tampon. Refuser un inventaire tronqué.
    let ids = unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut len, w!("USB"), flags) != CR_SUCCESS
            || !(1..=1_048_576).contains(&len)
        {
            return false;
        }
        let mut ids = vec![0u16; len as usize];
        if CM_Get_Device_ID_ListW(w!("USB"), ids.as_mut_ptr(), len, flags) != CR_SUCCESS {
            return false;
        }
        ids
    };
    for raw in ids.split(|n| *n == 0).filter(|s| !s.is_empty()) {
        let id = String::from_utf16_lossy(raw);
        let Some((vid, pid)) = id
            .split('\\')
            .nth(1)
            .and_then(|s| s.strip_prefix("VID_"))
            .and_then(|s| s.split_once("&PID_"))
        else {
            continue;
        };
        // Le nœud parent représente l’appareil, les interfaces composites ont un suffixe &MI_XX.
        if vid.len() == 4
            && pid.len() == 4
            && let Some(d) = Device::new(&format!("{vid}/{pid}"))
        {
            devices.push(d);
        }
    }
    true
}
