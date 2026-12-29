//! One-shot read of WDDM's primary GPU fan. Not a per-channel tach source.
use windows::{
    Wdk::Graphics::Direct3D::{
        D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMLUID,
        D3DKMT_PHYSICAL_ADAPTER_COUNT, D3DKMT_QUERYADAPTERINFO, D3DKMTCloseAdapter,
        D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo, KMTQAITYPE_ADAPTERPERFDATA,
        KMTQAITYPE_PHYSICALADAPTERCOUNT, KMTQUERYADAPTERINFOTYPE,
    },
    Win32::{
        Foundation::LUID,
        Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_REMOTE,
            DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_ERROR_NOT_FOUND, IDXGIFactory1,
        },
    },
};

fn one_nvidia(mut next: impl FnMut(u32) -> Result<Option<DXGI_ADAPTER_DESC1>, ()>) -> Option<LUID> {
    let mut found = None;
    let excluded = (DXGI_ADAPTER_FLAG_REMOTE.0 | DXGI_ADAPTER_FLAG_SOFTWARE.0) as u32;
    for i in 0..=16 {
        let Some(desc) = next(i).ok()? else {
            return found;
        };
        if i == 16 {
            return None; // no complete inventory
        }
        if desc.VendorId == 0x10de && desc.Flags & excluded == 0 {
            if found.is_some() {
                return None;
            }
            found = Some(desc.AdapterLuid);
        }
    }
    None
}

struct Adapter(u32);
impl Drop for Adapter {
    fn drop(&mut self) {
        // SAFETY: only the handle from our successful open.
        let _ = unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: self.0 }) };
    }
}

impl Adapter {
    // SAFETY: T must be the SDK struct required by kind.
    unsafe fn query<T>(&self, kind: KMTQUERYADAPTERINFOTYPE, out: &mut T) -> Option<()> {
        let mut q = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.0,
            Type: kind,
            pPrivateDriverData: std::ptr::from_mut(out).cast(),
            PrivateDriverDataSize: size_of::<T>() as u32,
        };
        (unsafe { D3DKMTQueryAdapterInfo(&mut q) }.0 == 0).then_some(())
    }
}

pub(super) fn main_rpm() -> Option<u32> {
    // SAFETY: enumerate desktop DXGI adapters; no device creation or write.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let luid = one_nvidia(|i| {
        // SAFETY: live factory and descriptors returned by DXGI.
        unsafe {
            match factory.EnumAdapters1(i) {
                Ok(a) => a.GetDesc1().map(Some).map_err(|_| ()),
                Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => Ok(None),
                Err(_) => Err(()),
            }
        }
    })?;
    let mut open = D3DKMT_OPENADAPTERFROMLUID {
        AdapterLuid: luid,
        hAdapter: 0,
    };
    // SAFETY: initialized ABI struct with a LUID from the current inventory.
    if unsafe { D3DKMTOpenAdapterFromLuid(&mut open) }.0 != 0 || open.hAdapter == 0 {
        return None;
    }
    let adapter = Adapter(open.hAdapter);
    let mut count = D3DKMT_PHYSICAL_ADAPTER_COUNT::default();
    let mut stats = D3DKMT_ADAPTER_PERFDATA {
        FanRPM: u32::MAX,
        ..Default::default()
    };
    // SAFETY: each query is paired with its matching SDK struct.
    unsafe {
        adapter.query(KMTQAITYPE_PHYSICALADAPTERCOUNT, &mut count)?;
        if count.Count != 1 {
            return None;
        }
        adapter.query(KMTQAITYPE_ADAPTERPERFDATA, &mut stats)?;
    }
    // SAFETY: the factory still lives. Reject a known topology change.
    (stats.PhysicalAdapterIndex == 0 && unsafe { factory.IsCurrent() }.as_bool())
        .then_some(stats.FanRPM)
}

#[cfg(test)]
#[test]
fn requires_complete_inventory_and_one_physical_nvidia_adapter() {
    let gpu = DXGI_ADAPTER_DESC1 {
        VendorId: 0x10de,
        AdapterLuid: LUID {
            LowPart: 12,
            HighPart: 0,
        },
        ..Default::default()
    };
    let remote = DXGI_ADAPTER_DESC1 {
        Flags: DXGI_ADAPTER_FLAG_REMOTE.0 as u32,
        ..gpu
    };
    let choose = |set: &[DXGI_ADAPTER_DESC1]| one_nvidia(|i| Ok(set.get(i as usize).copied()));
    assert_eq!(choose(&[remote, gpu]).map(|v| v.LowPart), Some(12));
    assert!(choose(&[remote]).is_none());
    assert!(choose(&[gpu, gpu]).is_none());
    assert!(one_nvidia(|i| if i == 0 { Ok(Some(gpu)) } else { Err(()) }).is_none());
    assert!(one_nvidia(|i| Ok(Some(if i == 0 { gpu } else { remote }))).is_none());
}
