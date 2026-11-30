use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::Command,
};
pub fn system_tool(name: &str) -> PathBuf {
    #[cfg(windows)]
    {
        let mut buffer = [0u16; 32768];
        let count = unsafe {
            windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
                buffer.as_mut_ptr(),
                buffer.len() as u32,
            )
        } as usize;
        if count > 0 && count < buffer.len() {
            return PathBuf::from(String::from_utf16_lossy(&buffer[..count])).join(name);
        }
    }
    PathBuf::from(name)
}

#[cfg(windows)]
pub fn quiet(c: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x08000000)
}
#[cfg(not(windows))]
pub fn quiet(c: &mut Command) -> &mut Command {
    c
}
pub fn lock_directory(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|_| "Не удалось создать папку приложения")?;
    #[cfg(windows)]
    {
        let output =
            quiet(Command::new(system_tool("whoami.exe")).args(["/user", "/fo", "csv", "/nh"]))
                .output()
                .map_err(|_| "Не удалось определить владельца данных")?;
        let output = String::from_utf8_lossy(&output.stdout);
        let sid = output
            .split('"')
            .find(|s| s.starts_with("S-1-"))
            .ok_or("Не удалось определить SID пользователя")?;
        let result = quiet(Command::new(system_tool("icacls.exe")).arg(dir).args([
            "/inheritance:r",
            "/grant:r",
            &format!("*{sid}:(OI)(CI)F"),
            "*S-1-5-18:(OI)(CI)F",
        ]))
        .output()
        .map_err(|_| "Не удалось ограничить доступ к данным")?;
        if !result.status.success() {
            return Err("Windows не разрешила защитить папку приложения".into());
        }
    }
    Ok(())
}
#[cfg(windows)]
pub fn protect(data: &[u8], decrypt: bool) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        if decrypt {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
    };
    if ok == 0 {
        return Err("Не удалось обработать защищённое хранилище Windows DPAPI".into());
    }
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
    unsafe {
        LocalFree(out.pbData as _);
    }
    Ok(bytes)
}
#[cfg(not(windows))]
pub fn protect(_: &[u8], _: bool) -> Result<Vec<u8>, String> {
    Err("Защищённое хранилище этой сборки требует Windows".into())
}

#[cfg(windows)]
pub struct ProcessJob(isize);
#[cfg(windows)]
unsafe impl Send for ProcessJob {}
#[cfg(windows)]
unsafe impl Sync for ProcessJob {}
#[cfg(windows)]
impl ProcessJob {
    pub fn new() -> Result<Self, String> {
        use windows_sys::Win32::{Foundation::CloseHandle, System::JobObjects::*};
        let h = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if h.is_null() {
            return Err("Не удалось создать контейнер процесса ядра".into());
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = unsafe {
            SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                &info as *const _ as _,
                std::mem::size_of_val(&info) as u32,
            )
        };
        if ok == 0 {
            unsafe {
                CloseHandle(h);
            }
            return Err("Не удалось настроить завершение ядра".into());
        }
        Ok(Self(h as isize))
    }
    pub fn assign(&self, pid: u32) -> Result<(), String> {
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::{
                JobObjects::AssignProcessToJobObject,
                Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE},
            },
        };
        let h = unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid) };
        if h.is_null() {
            return Err("Процесс ядра недоступен".into());
        }
        let ok = unsafe { AssignProcessToJobObject(self.0 as _, h) };
        unsafe {
            CloseHandle(h);
        }
        if ok == 0 {
            return Err("Windows не разрешила контролировать ядро".into());
        }
        Ok(())
    }
}
#[cfg(windows)]
impl Drop for ProcessJob {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0 as _);
        }
    }
}
#[cfg(not(windows))]
pub struct ProcessJob;
#[cfg(not(windows))]
impl ProcessJob {
    pub fn new() -> Result<Self, String> {
        Ok(Self)
    }
    pub fn assign(&self, _: u32) -> Result<(), String> {
        Ok(())
    }
}
pub fn is_admin() -> bool {
    #[cfg(windows)]
    {
        unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
    }
    #[cfg(not(windows))]
    {
        false
    }
}
#[cfg(windows)]
pub fn style_window(hwnd: isize) {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut std::ffi::c_void,
            attribute: u32,
            value: *const std::ffi::c_void,
            size: u32,
        ) -> i32;
    }
    let dark = 1i32;
    let round = 2i32;
    unsafe {
        DwmSetWindowAttribute(hwnd as _, 20, &dark as *const _ as _, 4);
        DwmSetWindowAttribute(hwnd as _, 33, &round as *const _ as _, 4);
    }
}
pub fn elevate() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let exe = std::env::current_exe().map_err(|_| "Не найден исполняемый файл")?;
        let path: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
        let verb: Vec<u16> = "runas\0".encode_utf16().collect();
        let args: Vec<u16> = "--elevated-restart\0".encode_utf16().collect();
        let result = unsafe {
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                path.as_ptr(),
                args.as_ptr(),
                std::ptr::null(),
                1,
            )
        };
        if result as isize <= 32 {
            return Err("Запуск с правами администратора отменён или не удался".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("Эта сборка предназначена для Windows".into())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProxyConfig {
    pub flags: u32,
    pub server: String,
    pub bypass: String,
    pub pac: String,
}
#[derive(Serialize, Deserialize)]
struct Journal {
    owner: u32,
    config: ProxyConfig,
}
#[cfg(windows)]
mod wininet {
    use super::ProxyConfig;
    use std::{ffi::c_void, ptr};
    #[repr(C)]
    #[derive(Copy, Clone)]
    union Value {
        number: u32,
        text: *mut u16,
        time: u64,
    }
    #[repr(C)]
    struct OptionW {
        kind: u32,
        value: Value,
    }
    #[repr(C)]
    struct OptionList {
        size: u32,
        connection: *mut u16,
        count: u32,
        error: u32,
        options: *mut OptionW,
    }
    #[link(name = "wininet")]
    extern "system" {
        fn InternetQueryOptionW(
            h: *mut c_void,
            kind: u32,
            buffer: *mut c_void,
            size: *mut u32,
        ) -> i32;
        fn InternetSetOptionW(h: *mut c_void, kind: u32, buffer: *mut c_void, size: u32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalFree(p: *mut c_void) -> *mut c_void;
    }
    unsafe fn take(p: *mut u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut len = 0;
        while *p.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
        GlobalFree(p as _);
        s
    }
    pub fn read() -> Result<ProxyConfig, String> {
        let mut options = [
            OptionW {
                kind: 1,
                value: Value { number: 0 },
            },
            OptionW {
                kind: 2,
                value: Value {
                    text: ptr::null_mut(),
                },
            },
            OptionW {
                kind: 3,
                value: Value {
                    text: ptr::null_mut(),
                },
            },
            OptionW {
                kind: 4,
                value: Value {
                    text: ptr::null_mut(),
                },
            },
        ];
        let mut list = OptionList {
            size: std::mem::size_of::<OptionList>() as u32,
            connection: ptr::null_mut(),
            count: 4,
            error: 0,
            options: options.as_mut_ptr(),
        };
        let mut size = list.size;
        if unsafe { InternetQueryOptionW(ptr::null_mut(), 75, &mut list as *mut _ as _, &mut size) }
            == 0
        {
            return Err("Не удалось сохранить настройки прокси Windows".into());
        }
        Ok(unsafe {
            ProxyConfig {
                flags: options[0].value.number,
                server: take(options[1].value.text),
                bypass: take(options[2].value.text),
                pac: take(options[3].value.text),
            }
        })
    }
    pub fn write(c: &ProxyConfig) -> Result<(), String> {
        let mut server: Vec<u16> = c.server.encode_utf16().chain(Some(0)).collect();
        let mut bypass: Vec<u16> = c.bypass.encode_utf16().chain(Some(0)).collect();
        let mut pac: Vec<u16> = c.pac.encode_utf16().chain(Some(0)).collect();
        let mut options = [
            OptionW {
                kind: 1,
                value: Value { number: c.flags },
            },
            OptionW {
                kind: 2,
                value: Value {
                    text: server.as_mut_ptr(),
                },
            },
            OptionW {
                kind: 3,
                value: Value {
                    text: bypass.as_mut_ptr(),
                },
            },
            OptionW {
                kind: 4,
                value: Value {
                    text: pac.as_mut_ptr(),
                },
            },
        ];
        let mut list = OptionList {
            size: std::mem::size_of::<OptionList>() as u32,
            connection: ptr::null_mut(),
            count: 4,
            error: 0,
            options: options.as_mut_ptr(),
        };
        if unsafe { InternetSetOptionW(ptr::null_mut(), 75, &mut list as *mut _ as _, list.size) }
            == 0
        {
            return Err("Не удалось применить настройки прокси Windows".into());
        }
        unsafe {
            InternetSetOptionW(ptr::null_mut(), 39, ptr::null_mut(), 0);
            InternetSetOptionW(ptr::null_mut(), 37, ptr::null_mut(), 0);
        }
        Ok(())
    }
}
pub fn enable_proxy(dir: &Path, port: u16) -> Result<(), String> {
    #[cfg(windows)]
    {
        let j = Journal {
            owner: std::process::id(),
            config: wininet::read()?,
        };
        std::fs::write(
            dir.join("proxy-recovery.json"),
            serde_json::to_vec(&j).unwrap(),
        )
        .map_err(|_| "Не удалось сохранить резервную копию прокси")?;
        let config = ProxyConfig {
            flags: 3,
            server: format!("http=127.0.0.1:{port};https=127.0.0.1:{port}"),
            bypass: "<local>;localhost;127.*;[::1]".into(),
            pac: String::new(),
        };
        if let Err(e) = wininet::write(&config) {
            let _ = recover_proxy(dir, None);
            return Err(e);
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (dir, port);
        Err("Системный прокси поддерживается в Windows".into())
    }
}
pub fn recover_proxy(dir: &Path, owner: Option<u32>) -> Result<(), String> {
    let path = dir.join("proxy-recovery.json");
    if !path.exists() {
        return Ok(());
    }
    let bytes = std::fs::read(&path).map_err(|_| "Не удалось прочитать резервную копию прокси")?;
    let j: Journal =
        serde_json::from_slice(&bytes).map_err(|_| "Повреждена резервная копия прокси")?;
    if owner.is_some_and(|p| p != j.owner) {
        return Ok(());
    }
    #[cfg(windows)]
    wininet::write(&j.config)?;
    std::fs::remove_file(path).map_err(|_| "Не удалось удалить резервную копию прокси")?;
    Ok(())
}
pub fn spawn_watchdog(dir: &Path) -> Result<(), String> {
    quiet(
        Command::new(std::env::current_exe().map_err(|_| "Не найден исполняемый файл")?)
            .arg("--watchdog")
            .arg(std::process::id().to_string())
            .arg(dir),
    )
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .spawn()
    .map_err(|_| "Не удалось запустить восстановление прокси")?;
    Ok(())
}
pub fn watchdog_if_requested() -> bool {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--elevated-restart") {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        return false;
    }
    if args.get(1).map(String::as_str) != Some("--watchdog") {
        return false;
    }
    if let (Some(pid), Some(dir)) = (args.get(2).and_then(|s| s.parse::<u32>().ok()), args.get(3)) {
        let expected = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|d| d.join("com.aqquma.vpn"));
        let dir = PathBuf::from(dir);
        if expected.as_deref() != Some(dir.as_path()) {
            return true;
        }
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::{
                Foundation::CloseHandle,
                System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
            };
            let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !h.is_null() {
                WaitForSingleObject(h, u32::MAX);
                CloseHandle(h);
            }
        }
        let _ = recover_proxy(&dir, Some(pid));
        let _ = std::fs::remove_file(dir.join(format!("runtime-{pid}.json")));
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if path.is_file()
                    && path.extension().is_some_and(|e| e == "json")
                    && (name.starts_with(&format!("probe-{pid}-"))
                        || name.starts_with(&format!("xray-{pid}-")))
                {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }
    true
}
