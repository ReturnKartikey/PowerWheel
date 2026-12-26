use std::sync::mpsc::Sender;

const PIPE_NAME: &str = r"\\.\pipe\powerwheel-rs-ipc-v1";
const MUTEX_NAME: &str = r"Local\PowerWheelRSSingleInstanceMutex";

/// Attempts to acquire the single-instance mutex. If another instance is already
/// running, sends `args` over the local named pipe and returns `None`.
pub fn acquire_single_instance(args: &[String]) -> Option<SingleInstanceGuard> {
    #[cfg(windows)]
    unsafe {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;

        let wide = crate::platform::win32_util::wide_null(MUTEX_NAME);
        let handle = CreateMutexW(None, false, PCWSTR(wide.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = windows::Win32::Foundation::CloseHandle(handle);
            send_args_to_existing(args);
            return None;
        }
        Some(SingleInstanceGuard {
            _handle: handle.0 as isize,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = args;
        Some(SingleInstanceGuard { _handle: 0 })
    }
}

pub struct SingleInstanceGuard {
    _handle: isize,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self._handle != 0 {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(
                    windows::Win32::Foundation::HANDLE(self._handle as *mut _),
                );
            }
        }
    }
}

#[cfg(windows)]
fn send_args_to_existing(args: &[String]) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GENERIC_WRITE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_NONE, OPEN_EXISTING,
    };

    let Ok(json) = serde_json::to_vec(args) else {
        return;
    };
    let wide = crate::platform::win32_util::wide_null(PIPE_NAME);
    for _ in 0..8 {
        unsafe {
            if let Ok(pipe) = CreateFileW(
                PCWSTR(wide.as_ptr()),
                GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            ) {
                let mut written = 0u32;
                let _ = WriteFile(pipe, Some(&json), Some(&mut written), None);
                let _ = CloseHandle(pipe);
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
}

/// Spawns a background named-pipe listener that forwards CLI argv arrays from secondary launches.
pub fn start_ipc_server(tx: Sender<Vec<String>>) {
    #[cfg(windows)]
    std::thread::Builder::new()
        .name("powerwheel-ipc".into())
        .spawn(move || {
            use windows::core::PCWSTR;
            use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
            use windows::Win32::Storage::FileSystem::{ReadFile, PIPE_ACCESS_INBOUND};
            use windows::Win32::System::Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
                PIPE_TYPE_BYTE, PIPE_WAIT,
            };

            let wide = crate::platform::win32_util::wide_null(PIPE_NAME);
            loop {
                unsafe {
                    let pipe = CreateNamedPipeW(
                        PCWSTR(wide.as_ptr()),
                        PIPE_ACCESS_INBOUND,
                        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                        4,
                        64 * 1024,
                        64 * 1024,
                        0,
                        None,
                    );
                    if pipe == INVALID_HANDLE_VALUE {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        continue;
                    }
                    let connected = ConnectNamedPipe(pipe, None).is_ok();
                    if connected {
                        let mut data = Vec::new();
                        let mut buf = [0u8; 4096];
                        loop {
                            let mut read = 0u32;
                            let ok = ReadFile(pipe, Some(&mut buf), Some(&mut read), None).is_ok();
                            if !ok || read == 0 {
                                break;
                            }
                            data.extend_from_slice(&buf[..read as usize]);
                            if data.len() > 1_048_576 {
                                break;
                            }
                        }
                        if let Ok(args) = serde_json::from_slice::<Vec<String>>(&data) {
                            let _ = tx.send(args);
                        }
                    }
                    let _ = DisconnectNamedPipe(pipe);
                    let _ = CloseHandle(pipe);
                }
            }
        })
        .ok();
    #[cfg(not(windows))]
    {
        let _ = tx;
    }
}
