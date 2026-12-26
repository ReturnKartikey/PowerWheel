/// Registers a Windows 11 Start Search / Taskbar Jump List with quick tasks for PowerWheel.
#[cfg(windows)]
pub fn register_jump_list() {
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW, ShellLink,
    };

    // PKEY_Title = {F29F85E0-4FF9-1068-AB91-08002B27B3D9}, PID 2
    const PKEY_TITLE: PROPERTYKEY = PROPERTYKEY {
        fmtid: windows::core::GUID::from_u128(0xF29F85E0_4FF9_1068_AB91_08002B27B3D9),
        pid: 2,
    };

    fn wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe_str = exe.to_string_lossy().to_string();
    let exe_w = wide_null(&exe_str);

    let tasks: &[(&str, &str, &str)] = &[
        ("Batch Window", "--batch", "Open PowerWheel RS Batch Drop workspace"),
        ("Settings", "--settings", "Open PowerWheel RS Settings"),
        ("About & Updates", "--settings --tab about", "Check for PowerWheel RS updates and diagnostics"),
    ];

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let res = (|| -> windows::core::Result<()> {
            let list: ICustomDestinationList =
                CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
            let mut max_slots = 0u32;
            let _removed: IObjectArray = list.BeginList(&mut max_slots)?;

            let collection: IObjectCollection =
                CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;

            for &(title, args, desc) in tasks {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                let args_w = wide_null(args);
                let desc_w = wide_null(desc);
                link.SetPath(PCWSTR(exe_w.as_ptr()))?;
                link.SetArguments(PCWSTR(args_w.as_ptr()))?;
                link.SetDescription(PCWSTR(desc_w.as_ptr()))?;
                link.SetIconLocation(PCWSTR(exe_w.as_ptr()), 0)?;

                let store: IPropertyStore = link.cast()?;
                let pv = PROPVARIANT::from(title);
                store.SetValue(&PKEY_TITLE, &pv)?;
                store.Commit()?;

                collection.AddObject(&link)?;
            }

            let arr: IObjectArray = collection.cast()?;
            list.AddUserTasks(&arr)?;
            list.CommitList()?;
            Ok(())
        })();
        if let Err(err) = res {
            crate::updater::log_warn("jumplist", &format!("failed registering Jump List: {err}"));
        } else {
            crate::updater::log_info("jumplist", "registered Windows Jump List tasks");
        }
        CoUninitialize();
    }
}

#[cfg(not(windows))]
pub fn register_jump_list() {}
