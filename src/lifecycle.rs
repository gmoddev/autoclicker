//! Per-user preferences and installation. Normal monitoring never writes startup settings.
use std::mem::zeroed;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn DataDirectory() -> PathBuf {
    if std::env::args().any(|A| A == "--complete-install" || A == "--setup-user-sid") {
        if let Some(Path) = Argument("--setup-data-directory")
            .map(PathBuf::from)
            .filter(|P| P.is_absolute() && P.file_name().is_some_and(|N| N == "PulseClick"))
        {
            return Path;
        }
    }
    crate::DataPath().parent().unwrap().to_path_buf()
}
fn Argument(Name: &str) -> Option<String> {
    std::env::args().skip_while(|A| A != Name).nth(1)
}
pub fn CurrentUserSid() -> Result<String, String> {
    let mut Buffer = vec![0u16; 32768];
    let Count =
        unsafe { crate::native::GetSystemDirectoryW(Buffer.as_mut_ptr(), Buffer.len() as u32) }
            as usize;
    if Count == 0 || Count >= Buffer.len() {
        return Err("The Windows system folder is unavailable.".into());
    }
    let Whoami = PathBuf::from(String::from_utf16_lossy(&Buffer[..Count])).join("whoami.exe");
    let Output = std::process::Command::new(Whoami)
        .args(["/user", "/fo", "csv", "/nh"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|E| E.to_string())?;
    String::from_utf8_lossy(&Output.stdout)
        .split('"')
        .find(|S| {
            S.starts_with("S-1-")
                && S.chars()
                    .all(|C| C == 'S' || C == '-' || C.is_ascii_digit())
        })
        .map(str::to_owned)
        .ok_or("Could not identify your Windows account.".into())
}
pub fn Log(Text: &str) {
    use std::io::Write;
    let Directory = if std::env::args()
        .any(|A| A == "--apply-maintenance" || A == "--prepare-machine-maintenance")
    {
        MaintenanceDirectory()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(DataDirectory)
    } else {
        DataDirectory()
    };
    let _ = std::fs::create_dir_all(&Directory);
    let Path = Directory.join("lifecycle.log");
    if std::fs::metadata(&Path).is_ok_and(|M| M.len() > 256 * 1024) {
        let _ = std::fs::write(&Path, []);
    }
    if let Ok(mut File) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(Path)
    {
        let _ = writeln!(File, "{Text}");
    }
}
pub const PREFERENCES_CHANGED: u32 = WM_APP + 70;
pub const EXIT_APP: u32 = WM_APP + 71;
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\PulseClick";
fn Wide(S: &str) -> Vec<u16> {
    S.encode_utf16().chain(Some(0)).collect()
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Preferences {
    pub Background: bool,
    pub Updates: bool,
    pub AutoStart: bool,
}
impl Preferences {
    pub fn Parse(Text: &str) -> Self {
        let mut P = Self::default();
        for Line in Text.lines() {
            match Line.trim() {
                "Background=true" => P.Background = true,
                "Updates=true" => P.Updates = true,
                "AutoStart=true" => P.AutoStart = true,
                _ => {}
            }
        }
        P
    }
    pub fn Text(self) -> String {
        format!(
            "Background={}\nUpdates={}\nAutoStart={}\n",
            self.Background, self.Updates, self.AutoStart
        )
    }
    pub fn Load() -> Self {
        let P = DataDirectory().join("Preferences.ini");
        if std::fs::metadata(&P).is_ok_and(|M| M.len() <= 4096) {
            Self::Parse(&std::fs::read_to_string(P).unwrap_or_default())
        } else {
            Self::default()
        }
    }
    pub fn Save(self, Exe: &Path) -> Result<(), String> {
        let File = DataDirectory().join("Preferences.ini");
        let Previous = Self::Load();
        AtomicWrite(&File, self.Text().as_bytes())?;
        let Startup = if let Some(Sid) = Argument("--setup-user-sid").filter(|S| {
            S.starts_with("S-1-")
                && S.chars()
                    .all(|C| C == 'S' || C == '-' || C.is_ascii_digit())
        }) {
            SetAutoStartAt(
                HKEY_USERS,
                &format!("{Sid}\\{RUN_KEY}"),
                Exe,
                self.AutoStart,
            )
        } else {
            SetAutoStart(RUN_KEY, Exe, self.AutoStart)
        };
        if let Err(E) = Startup {
            let _ = AtomicWrite(&File, Previous.Text().as_bytes());
            return Err(E);
        }
        Ok(())
    }
}
pub fn AtomicWrite(Path: &Path, Bytes: &[u8]) -> Result<(), String> {
    let Parent = Path.parent().ok_or("Invalid settings directory")?;
    std::fs::create_dir_all(Parent).map_err(|E| E.to_string())?;
    let Pending = Path.with_extension(format!("{}.pending", std::process::id()));
    std::fs::write(&Pending, Bytes).map_err(|E| E.to_string())?;
    let Result = Move(&Pending, Path);
    if Result.is_err() {
        let _ = std::fs::remove_file(Pending);
    }
    Result
}
fn Move(Source: &Path, Destination: &Path) -> Result<(), String> {
    if unsafe {
        MoveFileExW(
            Wide(&Source.to_string_lossy()).as_ptr(),
            Wide(&Destination.to_string_lossy()).as_ptr(),
            1 | 8,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
fn Registry(Subkey: &str) -> Result<Key, String> {
    RegistryAt(HKEY_CURRENT_USER, Subkey)
}
fn RegistryAt(Root: HKEY, Subkey: &str) -> Result<Key, String> {
    unsafe {
        let mut H = null_mut();
        let R = RegCreateKeyExW(
            Root,
            Wide(Subkey).as_ptr(),
            0,
            null(),
            0,
            KEY_SET_VALUE,
            null(),
            &mut H,
            null_mut(),
        );
        if R != 0 {
            return Err(format!("Could not save per-user registration ({R})"));
        }
        Ok(Key(H))
    }
}
fn StringValue(RegistryKey: &Key, Name: &str, Value: &str) -> Result<(), String> {
    let Text = Wide(Value);
    let R = unsafe {
        RegSetValueExW(
            RegistryKey.0,
            Wide(Name).as_ptr(),
            0,
            REG_SZ,
            Text.as_ptr().cast(),
            (Text.len() * 2) as u32,
        )
    };
    if R != 0 {
        Err(format!("Could not save {Name} ({R})"))
    } else {
        Ok(())
    }
}
fn DwordValue(RegistryKey: &Key, Name: &str, Value: u32) -> Result<(), String> {
    let R = unsafe {
        RegSetValueExW(
            RegistryKey.0,
            Wide(Name).as_ptr(),
            0,
            REG_DWORD,
            (&Value as *const u32).cast(),
            4,
        )
    };
    if R != 0 {
        Err(format!("Could not save {Name} ({R})"))
    } else {
        Ok(())
    }
}
fn SetAutoStart(Subkey: &str, Exe: &Path, Enabled: bool) -> Result<(), String> {
    SetAutoStartAt(HKEY_CURRENT_USER, Subkey, Exe, Enabled)
}
fn SetAutoStartAt(Root: HKEY, Subkey: &str, Exe: &Path, Enabled: bool) -> Result<(), String> {
    if Enabled {
        let K = RegistryAt(Root, Subkey)?;
        StringValue(
            &K,
            "PulseClick",
            &format!("\"{}\" --autostart", Exe.display()),
        )
    } else {
        unsafe {
            let mut H = null_mut();
            let R = RegOpenKeyExW(Root, Wide(Subkey).as_ptr(), 0, KEY_SET_VALUE, &mut H);
            if R == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            if R != 0 {
                return Err(format!("Could not update auto-start ({R})"));
            }
            let K = Key(H);
            let R = RegDeleteValueW(K.0, Wide("PulseClick").as_ptr());
            if R == 0 || R == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!("Could not disable auto-start ({R})"))
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    User,
    Machine,
}
impl Scope {
    fn Root(self) -> HKEY {
        if self == Self::Machine {
            HKEY_LOCAL_MACHINE
        } else {
            HKEY_CURRENT_USER
        }
    }
}
pub fn InstallDirectoryFor(Scope: Scope) -> Result<PathBuf, String> {
    let Variable = if Scope == Scope::Machine {
        "ProgramFiles"
    } else {
        "LOCALAPPDATA"
    };
    std::env::var_os(Variable)
        .map(|Root| InstallationAt(Path::new(&Root)))
        .ok_or_else(|| format!("The {Variable} installation folder is unavailable."))
}
fn InstallationAt(Root: &Path) -> PathBuf {
    Root.join("qck").join("PulseClick")
}
pub fn SamePath(A: &Path, B: &Path) -> bool {
    match (A.canonicalize(), B.canonicalize()) {
        (Ok(A), Ok(B)) => A
            .to_string_lossy()
            .eq_ignore_ascii_case(&B.to_string_lossy()),
        _ => {
            A.is_absolute()
                && B.is_absolute()
                && A.to_string_lossy()
                    .eq_ignore_ascii_case(&B.to_string_lossy())
        }
    }
}
pub fn ScopeForPath(Path: &Path) -> Option<Scope> {
    for Scope in [Scope::User, Scope::Machine] {
        if InstallDirectoryFor(Scope).is_ok_and(|D| SamePath(Path, &D.join("PulseClick.exe"))) {
            return Some(Scope);
        }
    }
    None
}
pub fn CurrentScope() -> Scope {
    std::env::current_exe()
        .ok()
        .and_then(|P| ScopeForPath(&P))
        .unwrap_or_else(|| {
            if std::env::args().any(|A| A == "--install-all-users") {
                Scope::Machine
            } else {
                Scope::User
            }
        })
}
pub fn InstallDirectory() -> Result<PathBuf, String> {
    InstallDirectoryFor(CurrentScope())
}
pub fn InstalledExe() -> Result<PathBuf, String> {
    Ok(InstallDirectory()?.join("PulseClick.exe"))
}
fn RegisterInstallation(Exe: &Path, Version: &str) -> Result<(), String> {
    let Root = ScopeForPath(Exe)
        .ok_or("The installation path is invalid.")?
        .Root();
    let K = RegistryAt(Root, UNINSTALL_KEY)?;
    for (N, V) in [
        ("DisplayName", "PulseClick".to_string()),
        ("DisplayVersion", Version.trim_start_matches('v').into()),
        ("Publisher", "gmoddev".into()),
        (
            "InstallLocation",
            Exe.parent().unwrap().display().to_string(),
        ),
        ("DisplayIcon", Exe.display().to_string()),
        (
            "UninstallString",
            format!("\"{}\" --uninstall", Exe.display()),
        ),
    ] {
        StringValue(&K, N, &V)?;
    }
    DwordValue(&K, "NoModify", 1)?;
    DwordValue(&K, "NoRepair", 1)?;
    let K = RegistryAt(
        Root,
        "Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\PulseClick.exe",
    )?;
    StringValue(&K, "", &Exe.display().to_string())
}
fn StartMenuLink() -> Result<PathBuf, String> {
    StartMenuLinkFor(CurrentScope())
}
pub fn UserShortcut() -> Result<PathBuf, String> {
    if let Some(Path) = Argument("--setup-user-shortcut")
        .map(PathBuf::from)
        .filter(|P| P.is_absolute() && P.file_name().is_some_and(|N| N == "PulseClick.lnk"))
    {
        return Ok(Path);
    }
    StartMenuLinkFor(Scope::User)
}
fn StartMenuLinkFor(Scope: Scope) -> Result<PathBuf, String> {
    unsafe {
        use windows_sys::Win32::UI::Shell::{
            FOLDERID_CommonPrograms, FOLDERID_Programs, SHGetKnownFolderPath,
        };
        let mut Text = null_mut();
        let Folder = if Scope == Scope::Machine {
            &FOLDERID_CommonPrograms
        } else {
            &FOLDERID_Programs
        };
        if SHGetKnownFolderPath(Folder, 0, null_mut(), &mut Text) < 0 || Text.is_null() {
            return Err("Start menu directory is unavailable".into());
        }
        let mut N = 0;
        while N < 32768 && *Text.add(N) != 0 {
            N += 1;
        }
        let Path = PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(
            Text, N,
        )))
        .join("PulseClick.lnk");
        windows_sys::Win32::System::Com::CoTaskMemFree(Text.cast());
        Ok(Path)
    }
}
fn Shortcut(Link: &Path, Exe: &Path) -> Result<(), String> {
    unsafe {
        use std::ffi::c_void;
        use windows_sys::core::GUID;
        use windows_sys::Win32::System::Com::*;
        struct Object(*mut c_void);
        impl Drop for Object {
            fn drop(&mut self) {
                unsafe {
                    let V = *(self.0 as *const *const *const c_void);
                    let Release: unsafe extern "system" fn(*mut c_void) -> u32 =
                        std::mem::transmute(*V.add(2));
                    Release(self.0);
                }
            }
        }
        unsafe fn Method<T: Copy>(O: *mut c_void, I: usize) -> T {
            unsafe {
                let V = *(O as *const *const *const c_void);
                std::mem::transmute_copy(&*V.add(I))
            }
        }
        let Initialized = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let Result = (|| {
            let mut Raw = null_mut();
            let Class = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
            let Interface = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
            if CoCreateInstance(
                &Class,
                null_mut(),
                CLSCTX_INPROC_SERVER,
                &Interface,
                &mut Raw,
            ) < 0
            {
                return Err("Cannot create Start menu shortcut".into());
            }
            let Shell = Object(Raw);
            let SetPath: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
                Method(Shell.0, 20);
            if SetPath(Shell.0, Wide(&Exe.to_string_lossy()).as_ptr()) < 0 {
                return Err("Cannot set shortcut destination".into());
            }
            let Query: unsafe extern "system" fn(
                *mut c_void,
                *const GUID,
                *mut *mut c_void,
            ) -> i32 = Method(Shell.0, 0);
            let PersistId = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);
            let mut Raw = null_mut();
            if Query(Shell.0, &PersistId, &mut Raw) < 0 {
                return Err("Cannot save shortcut".into());
            }
            let Persist = Object(Raw);
            let Save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 =
                Method(Persist.0, 6);
            if let Some(Parent) = Link.parent() {
                std::fs::create_dir_all(Parent).map_err(|E| E.to_string())?;
            }
            if Save(Persist.0, Wide(&Link.to_string_lossy()).as_ptr(), 1) < 0 {
                return Err("Cannot write Start menu shortcut".into());
            }
            Ok(())
        })();
        if Initialized {
            CoUninitialize();
        }
        Result
    }
}
pub fn Install(P: Preferences, Scope: Scope) -> Result<PathBuf, String> {
    let Source = std::env::current_exe().map_err(|E| E.to_string())?;
    let Target = InstallDirectoryFor(Scope)?.join("PulseClick.exe");
    InstallImage(&Source, &Target).map_err(|E| {
        format!(
            "Could not install the application in {}: {E}",
            Target.parent().unwrap().display()
        )
    })?;
    P.Save(&Target)
        .map_err(|E| format!("Could not save your installation choices: {E}"))?;
    RegisterInstallation(&Target, env!("CARGO_PKG_VERSION"))
        .map_err(|E| format!("Could not register the installation: {E}"))?;
    if let Err(E) = StartMenuLinkFor(Scope).and_then(|Link| Shortcut(&Link, &Target)) {
        Log(&format!("[PulseClick:Setup] {E}"));
    }
    if Scope == Scope::Machine {
        if let Ok(Link) = UserShortcut() {
            if Link.exists() {
                Shortcut(&Link, &Target)?;
            }
        }
        let Sid = Argument("--setup-user-sid")
            .map(Ok)
            .unwrap_or_else(CurrentUserSid)?;
        if Sid.starts_with("S-1-")
            && Sid
                .chars()
                .all(|C| C == 'S' || C == '-' || C.is_ascii_digit())
        {
            unsafe {
                RegDeleteKeyW(
                    HKEY_USERS,
                    Wide(&format!("{Sid}\\{UNINSTALL_KEY}")).as_ptr(),
                );
                RegDeleteKeyW(HKEY_USERS,Wide(&format!("{Sid}\\Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\PulseClick.exe")).as_ptr());
            }
        }
    }
    Ok(Target)
}
fn InstallImage(Source: &Path, Target: &Path) -> Result<(), String> {
    std::fs::create_dir_all(Target.parent().unwrap()).map_err(|E| E.to_string())?;
    if Source.canonicalize().ok() != Target.canonicalize().ok() || !Target.exists() {
        let Pending = Target.with_extension("install.pending");
        std::fs::copy(&Source, &Pending).map_err(|E| E.to_string())?;
        if let Err(E) = Move(&Pending, &Target) {
            let _ = std::fs::remove_file(Pending);
            return Err(format!(
                "Close the installed copy of PulseClick and try again. {E}"
            ));
        }
    }
    Ok(())
}
pub fn Launch(Exe: &Path, Background: bool) -> Result<(), String> {
    let mut C = std::process::Command::new(Exe);
    C.creation_flags(CREATE_NO_WINDOW);
    if Background {
        C.arg("--background");
    }
    C.spawn().map(|_| ()).map_err(|E| E.to_string())
}
pub fn IsAdministrator() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}
pub fn Elevate(Exe: &Path, Arguments: &str) -> Result<(), String> {
    let Result = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            null_mut(),
            Wide("runas").as_ptr(),
            Wide(&Exe.to_string_lossy()).as_ptr(),
            Wide(Arguments).as_ptr(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if Result as isize <= 32 {
        Err("Windows did not approve administrator access. Nothing was changed.".into())
    } else {
        Ok(())
    }
}
pub struct ElevatedProcess(HANDLE);
impl ElevatedProcess {
    #[cfg(test)]
    pub fn TrackProcess(Pid: u32) -> Result<Self, String> {
        let Handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                Pid,
            )
        };
        if Handle.is_null() {
            Err("Could not track the test worker.".into())
        } else {
            Ok(Self(Handle))
        }
    }
    pub fn Finished(&self) -> Result<bool, String> {
        match unsafe { WaitForSingleObject(self.0, 0) } {
            0 => Ok(true),
            258 => Ok(false),
            _ => Err("Windows could not read the installer process status.".into()),
        }
    }
}
impl Drop for ElevatedProcess {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub fn ElevateTracked(Exe: &Path, Arguments: &str) -> Result<ElevatedProcess, String> {
    use windows_sys::Win32::UI::Shell::*;
    let Verb = Wide("runas");
    let File = Wide(&Exe.to_string_lossy());
    let Args = Wide(Arguments);
    let mut Info: SHELLEXECUTEINFOW = unsafe { zeroed() };
    Info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    Info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    Info.lpVerb = Verb.as_ptr();
    Info.lpFile = File.as_ptr();
    Info.lpParameters = Args.as_ptr();
    Info.nShow = SW_HIDE;
    if unsafe { ShellExecuteExW(&mut Info) } == 0 || Info.hProcess.is_null() {
        return Err(
            "Windows did not start the administrator installer. Nothing was changed.".into(),
        );
    }
    Ok(ElevatedProcess(Info.hProcess))
}
pub fn MigrateLegacy() -> Result<bool, String> {
    let Current = std::env::current_exe().map_err(|E| E.to_string())?;
    let Legacy = std::env::var_os("LOCALAPPDATA")
        .map(|P| PathBuf::from(P).join("Programs/PulseClick/PulseClick.exe"));
    if Legacy.is_some_and(|P| SamePath(&Current, &P)) {
        let Target = Install(Preferences::Load(), Scope::User)?;
        Launch(
            &Target,
            std::env::args().any(|A| A == "--background" || A == "--autostart"),
        )?;
        return Ok(true);
    }
    Ok(false)
}
fn Creation(H: HANDLE) -> Option<u64> {
    unsafe {
        let (mut A, mut B, mut C, mut D) = (zeroed(), zeroed(), zeroed(), zeroed());
        if GetProcessTimes(H, &mut A, &mut B, &mut C, &mut D) == 0 {
            None
        } else {
            Some((A.dwHighDateTime as u64) << 32 | A.dwLowDateTime as u64)
        }
    }
}

/// One current-version monitor per user's data directory. Setup and tests bypass it.
pub struct Instance(HANDLE);
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
impl Instance {
    pub fn Open() -> Result<Option<Self>, String> {
        unsafe {
            let Hash = DataDirectory()
                .to_string_lossy()
                .bytes()
                .fold(1469598103934665603u64, |H, B| {
                    (H ^ B as u64).wrapping_mul(1099511628211)
                });
            let Name = Wide(&format!("Local\\PulseClick-{Hash:x}"));
            let H = CreateMutexW(null(), 0, Name.as_ptr());
            if H.is_null() {
                return Err("Cannot reserve monitor instance".into());
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(H);
                return Ok(None);
            }
            Ok(Some(Self(H)))
        }
    }
}
pub fn ShowExisting() {
    unsafe {
        let H = FindWindowW(Wide("PulseClickWindow").as_ptr(), null());
        if !H.is_null() {
            ShowWindow(H, SW_RESTORE);
            SetForegroundWindow(H);
        }
    }
}

/// Receipts are fixed-size local instructions for a short-lived copy of this EXE.
/// A helper waits for the exact original process, verifies both images, and only
/// then replaces that original executable. It has no network or elevated rights.
fn MaintenanceDirectory() -> PathBuf {
    if std::env::args().any(|A| A == "--apply-maintenance" || A == "--prepare-machine-maintenance")
    {
        if let Some(Path) = Argument("--maintenance-directory")
            .map(PathBuf::from)
            .filter(|P| P.is_absolute() && P.file_name().is_some_and(|N| N == "Maintenance"))
        {
            return Path;
        }
    }
    DataDirectory().join("Maintenance")
}
pub fn HasStagedUpdate() -> bool {
    let Directory = MaintenanceDirectory();
    let Receipt = Directory.join("Receipt.json");
    if !std::fs::metadata(&Receipt).is_ok_and(|M| M.len() <= 16384) {
        return false;
    }
    let Ok(Bytes) = std::fs::read(&Receipt) else {
        return false;
    };
    let Ok(R) = serde_json::from_slice::<serde_json::Value>(&Bytes) else {
        return false;
    };
    let Some(Target) = R["Target"].as_str().map(Path::new) else {
        return false;
    };
    R["Mode"] == "Update"
        && std::env::current_exe().is_ok_and(|P| SamePath(Target, &P))
        && ScopeForPath(Target).is_some()
        && R["Version"]
            .as_str()
            .is_some_and(|V| crate::updates::Newer(V, env!("CARGO_PKG_VERSION")))
        && std::fs::read(Target)
            .is_ok_and(|B| crate::updates::Digest(&B).is_ok_and(|D| R["OldDigest"] == D))
        && ReadImage(&Directory.join("Update.exe")).is_ok_and(|B| {
            crate::updates::VerifyImage(
                &B,
                R["Digest"].as_str().unwrap_or(""),
                R["Size"].as_u64().unwrap_or(0),
            )
            .is_ok()
        })
}
pub fn StageUpdate(
    Release: &crate::updates::Release,
    Bytes: &[u8],
    Background: bool,
) -> Result<(), String> {
    crate::updates::VerifyImage(Bytes, &Release.Digest, Release.Size)?;
    let Target = std::env::current_exe().map_err(|E| E.to_string())?;
    if ScopeForPath(&Target).is_none() {
        return Err("Install PulseClick to use automatic updates.".into());
    }
    let Old = std::fs::read(&Target).map_err(|E| E.to_string())?;
    let Directory = MaintenanceDirectory();
    std::fs::create_dir_all(&Directory).map_err(|E| E.to_string())?;
    AtomicWrite(&Directory.join("Update.exe"), Bytes)?;
    let Receipt = serde_json::json!({"Mode":"Update","Target":Target.to_string_lossy(),"OldDigest":crate::updates::Digest(&Old)?,"Digest":Release.Digest,"Size":Release.Size,"Version":Release.Version,"Background":Background});
    PrepareMaintenance(Receipt)
}
pub fn BeginUninstall() -> Result<(), String> {
    let Target = InstalledExe()?;
    let Old = std::fs::read(&Target).map_err(|E| E.to_string())?;
    unsafe {
        let Main = FindWindowW(Wide("PulseClickWindow").as_ptr(), null());
        if !Main.is_null() {
            let mut Pid = 0;
            GetWindowThreadProcessId(Main, &mut Pid);
            let H = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, Pid);
            if !H.is_null() {
                let mut Path = vec![0u16; 32768];
                let mut N = Path.len() as u32;
                if QueryFullProcessImageNameW(H, 0, Path.as_mut_ptr(), &mut N) != 0
                    && PathBuf::from(String::from_utf16_lossy(&Path[..N as usize]))
                        .canonicalize()
                        .ok()
                        == Target.canonicalize().ok()
                {
                    PostMessageW(Main, EXIT_APP, 0, 0);
                    PostMessageW(Main, WM_CLOSE, 0, 0);
                }
                CloseHandle(H);
            }
        }
    }
    let Receipt = serde_json::json!({"Mode":"Uninstall","Target":Target.to_string_lossy(),"OldDigest":crate::updates::Digest(&Old)?});
    PrepareMaintenance(Receipt)?;
    StartMaintenance()
}
fn PrepareMaintenance(mut Receipt: serde_json::Value) -> Result<(), String> {
    unsafe {
        let Directory = MaintenanceDirectory();
        std::fs::create_dir_all(&Directory).map_err(|E| E.to_string())?;
        Receipt["Pid"] = serde_json::json!(std::process::id());
        if Receipt["UserSid"].is_null() {
            Receipt["UserSid"] = serde_json::json!(Argument("--setup-user-sid")
                .map(Ok)
                .unwrap_or_else(CurrentUserSid)?);
        }
        if Receipt["UserShortcut"].is_null() {
            if let Ok(Link) = UserShortcut() {
                Receipt["UserShortcut"] = serde_json::json!(Link.to_string_lossy());
            }
        }
        Receipt["Creation"] = serde_json::json!(
            Creation(GetCurrentProcess()).ok_or("Cannot validate maintenance owner")?
        );
        let Helper = Directory.join("PulseClickMaintenance.exe");
        std::fs::copy(std::env::current_exe().map_err(|E| E.to_string())?, &Helper)
            .map_err(|E| format!("Maintenance is already active or unavailable: {E}"))?;
        AtomicWrite(
            &Directory.join("Receipt.json"),
            serde_json::to_string(&Receipt)
                .map_err(|E| E.to_string())?
                .as_bytes(),
        )?;
        Ok(())
    }
}
pub fn StartMaintenance() -> Result<(), String> {
    StartMaintenanceWithConsent(false)
}
pub fn StartMaintenanceWithConsent(Consent: bool) -> Result<(), String> {
    unsafe {
        let ReceiptPath = MaintenanceDirectory().join("Receipt.json");
        if std::fs::metadata(&ReceiptPath)
            .map_err(|E| E.to_string())?
            .len()
            > 16384
        {
            return Err("Invalid maintenance receipt".into());
        }
        let Receipt =
            serde_json::from_slice(&std::fs::read(&ReceiptPath).map_err(|E| E.to_string())?)
                .map_err(|E| E.to_string())?;
        PrepareMaintenance(Receipt)?;
        let Token = format!(
            "{}-{}",
            std::process::id(),
            Creation(GetCurrentProcess()).ok_or("Cannot validate maintenance owner")?
        );
        let Helper = MaintenanceDirectory().join("PulseClickMaintenance.exe");
        if CurrentScope() == Scope::Machine {
            if !IsAdministrator() && !Consent {
                return Err("An update is ready. Open Settings and select Install update to approve the all-users update.".into());
            }
            let Arguments = format!(
                "--prepare-machine-maintenance {Token} --maintenance-directory \"{}\"",
                MaintenanceDirectory().display()
            );
            let Installed = InstalledExe()?;
            if IsAdministrator() {
                std::process::Command::new(Installed)
                    .args([
                        "--prepare-machine-maintenance",
                        &Token,
                        "--maintenance-directory",
                    ])
                    .arg(MaintenanceDirectory())
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|E| E.to_string())?;
                return Ok(());
            }
            return Elevate(&Installed, &Arguments);
        }
        std::process::Command::new(Helper)
            .arg("--apply-maintenance")
            .arg(Token)
            .arg("--maintenance-directory")
            .arg(MaintenanceDirectory())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|E| E.to_string())?;
        Ok(())
    }
}
pub fn PrepareMachineMaintenance() -> Result<(), String> {
    let Source = std::env::current_exe().map_err(|E| E.to_string())?;
    if ScopeForPath(&Source) != Some(Scope::Machine) || !IsAdministrator() {
        return Err("An all-users update must be approved from the installed application.".into());
    }
    let Token = Argument("--prepare-machine-maintenance").ok_or("Missing maintenance token")?;
    let Directory = InstallDirectoryFor(Scope::Machine)?.join("Maintenance");
    let Helper = Directory.join("PulseClickMaintenance.exe");
    InstallImage(&Source, &Helper)?;
    let Created = unsafe { Creation(GetCurrentProcess()) }
        .ok_or("Cannot identify the maintenance controller")?;
    std::process::Command::new(Helper)
        .args(["--apply-maintenance", &Token, "--maintenance-directory"])
        .arg(MaintenanceDirectory())
        .arg("--controller-pid")
        .arg(std::process::id().to_string())
        .arg("--controller-created")
        .arg(Created.to_string())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|E| E.to_string())?;
    Ok(())
}
fn WaitForOwner(Pid: u32, Created: u64) -> Result<(), String> {
    unsafe {
        let Handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            Pid,
        );
        if Handle.is_null() {
            return if GetLastError() == ERROR_INVALID_PARAMETER {
                Ok(())
            } else {
                Err("Cannot validate the closing process".into())
            };
        }
        let Same = Creation(Handle) == Some(Created);
        let Result = if Same {
            WaitForSingleObject(Handle, 30_000)
        } else {
            0
        };
        CloseHandle(Handle);
        if Result != 0 {
            Err("Maintenance postponed: PulseClick is still closing".into())
        } else {
            Ok(())
        }
    }
}
pub fn ApplyMaintenance() -> Result<(), String> {
    if let Some(Pid) = Argument("--controller-pid") {
        WaitForOwner(
            Pid.parse().map_err(|_| "Invalid controller process")?,
            Argument("--controller-created")
                .and_then(|V| V.parse().ok())
                .ok_or("Invalid controller identity")?,
        )?;
    }
    let Directory = MaintenanceDirectory();
    let ReceiptFile = Directory.join("Receipt.json");
    if std::fs::metadata(&ReceiptFile)
        .map_err(|E| E.to_string())?
        .len()
        > 16384
    {
        return Err("Invalid maintenance receipt".into());
    }
    let R: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&ReceiptFile).map_err(|E| E.to_string())?)
            .map_err(|E| E.to_string())?;
    let Pid = u32::try_from(R["Pid"].as_u64().ok_or("Invalid maintenance owner")?)
        .map_err(|_| "Invalid process ID")?;
    let Token = std::env::args()
        .skip_while(|A| A != "--apply-maintenance")
        .nth(1)
        .ok_or("Missing maintenance token")?;
    if Token
        != format!(
            "{Pid}-{}",
            R["Creation"].as_u64().ok_or("Invalid owner identity")?
        )
    {
        return Err("Maintenance receipt was superseded; retry the operation".into());
    }
    unsafe {
        let H = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            Pid,
        );
        if !H.is_null() {
            let Same = Creation(H) == R["Creation"].as_u64();
            let Wait = if Same {
                WaitForSingleObject(H, 30_000)
            } else {
                0
            };
            CloseHandle(H);
            if Same && Wait != 0 {
                return Err("Maintenance postponed: PulseClick is still closing".into());
            }
        } else if GetLastError() != ERROR_INVALID_PARAMETER {
            return Err("Cannot validate the closing process".into());
        }
    }
    let Target = PathBuf::from(R["Target"].as_str().ok_or("Invalid update target")?);
    if !Target.is_absolute()
        || Target == std::env::current_exe().map_err(|E| E.to_string())?
        || ScopeForPath(&Target).is_none()
    {
        return Err("Invalid maintenance target".into());
    }
    let Old = ReadImage(&Target)?;
    if crate::updates::Digest(&Old)? != R["OldDigest"].as_str().unwrap_or("") {
        return Err("The installed image changed; maintenance was cancelled".into());
    }
    match R["Mode"].as_str() {
        Some("Update") => {
            let Version = R["Version"].as_str().ok_or("Missing update version")?;
            if !crate::updates::Newer(Version, env!("CARGO_PKG_VERSION")) {
                return Err("Update is no longer newer than this build".into());
            }
            let Staged = Directory.join("Update.exe");
            let New = ReadImage(&Staged)?;
            if ScopeForPath(&Target) == Some(Scope::Machine) {
                crate::updates::VerifyPublishedUpdate(&New, Version)?;
            }
            let Backup = Target.with_extension("previous.exe");
            ReplaceUpdateImage(
                &Target,
                &New,
                R["OldDigest"].as_str().unwrap_or(""),
                R["Digest"].as_str().unwrap_or(""),
                R["Size"].as_u64().unwrap_or(0),
            )?;
            let _ = std::fs::remove_file(&Staged);
            if let Err(E) = if R["Restart"].as_bool().unwrap_or(false) {
                Launch(&Target, R["Background"].as_bool().unwrap_or(true))
            } else {
                Ok(())
            } {
                let _ = Move(&Backup, &Target);
                return Err(format!(
                    "Update could not launch; previous image restored: {E}"
                ));
            }
            RegisterInstallation(&Target, Version)?;
        }
        Some("Uninstall") => {
            let Scope = ScopeForPath(&Target).ok_or("Invalid uninstall target")?;
            if !SamePath(&Target, &InstallDirectoryFor(Scope)?.join("PulseClick.exe")) {
                return Err("Uninstall target is not the per-user installation".into());
            }
            // Give the explicitly closed monitor time to release its image. No
            // process is terminated; a busy image leaves registration intact.
            let Start = std::time::Instant::now();
            loop {
                match std::fs::remove_file(&Target) {
                    Ok(()) => break,
                    Err(E) => {
                        if Start.elapsed().as_secs() >= 15 {
                            return Err(format!("Close PulseClick and retry uninstall: {E}"));
                        }
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                }
            }
            if let Some(Sid) = R["UserSid"].as_str().filter(|S| {
                S.starts_with("S-1-")
                    && S.chars()
                        .all(|C| C == 'S' || C == '-' || C.is_ascii_digit())
            }) {
                SetAutoStartAt(HKEY_USERS, &format!("{Sid}\\{RUN_KEY}"), &Target, false)?;
            } else {
                SetAutoStart(RUN_KEY, &Target, false)?;
            }
            unsafe {
                RegDeleteKeyW(Scope.Root(), Wide(UNINSTALL_KEY).as_ptr());
                RegDeleteKeyW(
                    Scope.Root(),
                    Wide("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\PulseClick.exe")
                        .as_ptr(),
                );
            }
            let _ = std::fs::remove_file(Target.with_extension("previous.exe"));
            if let Ok(Link) = StartMenuLinkFor(Scope) {
                let _ = std::fs::remove_file(Link);
            }
            if let Some(Link) = R["UserShortcut"]
                .as_str()
                .map(Path::new)
                .filter(|P| P.is_absolute() && P.file_name().is_some_and(|N| N == "PulseClick.lnk"))
            {
                let _ = std::fs::remove_file(Link);
            }
            let _ = std::fs::remove_dir(Target.parent().unwrap());
            let PreferencesFile = Directory
                .parent()
                .ok_or("Invalid maintenance folder")?
                .join("Preferences.ini");
            let mut P =
                Preferences::Parse(&std::fs::read_to_string(&PreferencesFile).unwrap_or_default());
            P.AutoStart = false;
            let _ = AtomicWrite(&PreferencesFile, P.Text().as_bytes());
        }
        _ => return Err("Unknown maintenance mode".into()),
    }
    let _ = std::fs::remove_file(ReceiptFile);
    Ok(())
}
fn ReadImage(Path: &Path) -> Result<Vec<u8>, String> {
    let N = std::fs::metadata(Path).map_err(|E| E.to_string())?.len();
    if N == 0 || N > crate::updates::MAX_IMAGE_BYTES {
        return Err("Executable size is outside the update budget".into());
    }
    std::fs::read(Path).map_err(|E| E.to_string())
}
fn ReplaceUpdateImage(
    Target: &Path,
    New: &[u8],
    OldDigest: &str,
    Digest: &str,
    Size: u64,
) -> Result<(), String> {
    crate::updates::VerifyImage(New, Digest, Size)?;
    let Old = ReadImage(Target)?;
    if crate::updates::Digest(&Old)? != OldDigest {
        return Err("The installed image changed; maintenance was cancelled".into());
    }
    AtomicWrite(&Target.with_extension("previous.exe"), &Old)?;
    // Write the verified bytes into the protected destination directory. Never
    // move a user-writable staged file into a machine installation after checking it.
    AtomicWrite(Target, New)
}

#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn BothScopesUseTheUnifiedApplicationFolder() {
        assert!(CurrentUserSid().unwrap().starts_with("S-1-"));
        assert_eq!(
            InstallationAt(Path::new("C:\\InstallLoc")),
            PathBuf::from("C:\\InstallLoc\\qck\\PulseClick")
        );
        assert_eq!(Scope::User.Root(), HKEY_CURRENT_USER);
        assert_eq!(Scope::Machine.Root(), HKEY_LOCAL_MACHINE);
        for Scope in [Scope::User, Scope::Machine] {
            let Target = InstallDirectoryFor(Scope).unwrap().join("PulseClick.exe");
            assert_eq!(ScopeForPath(&Target), Some(Scope));
            assert_eq!(
                ScopeForPath(&Target.with_file_name("PulseClickSetup.exe")),
                None
            );
        }
        assert!(!SamePath(
            Path::new("Missing.exe"),
            Path::new("OtherMissing.exe")
        ));
    }
    #[test]
    fn VerifiedUpdateReplacesTheInstalledImageAndKeepsABackup() {
        use std::os::windows::fs::OpenOptionsExt;
        let Directory =
            std::env::temp_dir().join(format!("PulseClick-UpdateTest-{}", std::process::id()));
        let Target = InstallationAt(&Directory).join("PulseClick.exe");
        std::fs::create_dir_all(Target.parent().unwrap()).unwrap();
        let Old = b"Old installed image";
        std::fs::write(&Target, Old).unwrap();
        let mut New = vec![0u8; 1024];
        New[..2].copy_from_slice(b"MZ");
        New[60..64].copy_from_slice(&128u32.to_le_bytes());
        New[128..132].copy_from_slice(b"PE\0\0");
        New[132..134].copy_from_slice(&0x8664u16.to_le_bytes());
        New[152..154].copy_from_slice(&0x20bu16.to_le_bytes());
        New[220..222].copy_from_slice(&2u16.to_le_bytes());
        New.extend_from_slice(b"PulseClick.Desktop");
        let Digest = crate::updates::Digest(&New).unwrap();
        let OldDigest = crate::updates::Digest(Old).unwrap();
        assert!(
            ReplaceUpdateImage(&Target, &New, "wrong old digest", &Digest, New.len() as u64)
                .is_err()
        );
        let mut Corrupt = New.clone();
        Corrupt[500] = 1;
        assert!(
            ReplaceUpdateImage(&Target, &Corrupt, &OldDigest, &Digest, New.len() as u64).is_err()
        );
        assert_eq!(std::fs::read(&Target).unwrap(), Old);
        let Lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&Target)
            .unwrap();
        assert!(ReplaceUpdateImage(&Target, &New, &OldDigest, &Digest, New.len() as u64).is_err());
        assert_eq!(std::fs::read(&Target).unwrap(), Old);
        drop(Lock);
        ReplaceUpdateImage(&Target, &New, &OldDigest, &Digest, New.len() as u64).unwrap();
        assert_eq!(std::fs::read(&Target).unwrap(), New);
        assert_eq!(
            std::fs::read(Target.with_extension("previous.exe")).unwrap(),
            Old
        );
        std::fs::remove_file(Target.with_extension("previous.exe")).unwrap();
        std::fs::remove_file(&Target).unwrap();
        std::fs::remove_dir(Target.parent().unwrap()).unwrap();
        std::fs::remove_dir(Directory.join("qck")).unwrap();
        std::fs::remove_dir(Directory).unwrap();
    }
    #[test]
    fn PreferencesAreExplicitAndRoundTrip() {
        assert_eq!(Preferences::Parse(""), Preferences::default());
        let P = Preferences {
            Background: true,
            Updates: true,
            AutoStart: false,
        };
        assert_eq!(Preferences::Parse(&P.Text()), P);
        assert!(!Preferences::Parse("Updates=yes\nAutoStart=1").Updates);
    }
    #[test]
    fn InstallImageReplacesOnlyItsTargetAndPreservesALockedCopy() {
        use std::os::windows::fs::OpenOptionsExt;
        let Directory =
            std::env::temp_dir().join(format!("PulseClick-InstallTest-{}", std::process::id()));
        std::fs::create_dir_all(&Directory).unwrap();
        let Source = Directory.join("Setup.exe");
        let Target = Directory.join("Installed/PulseClick.exe");
        std::fs::write(&Source, b"First version").unwrap();
        InstallImage(&Source, &Target).unwrap();
        assert_eq!(std::fs::read(&Target).unwrap(), b"First version");
        let Locked = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&Target)
            .unwrap();
        std::fs::write(&Source, b"Second version").unwrap();
        assert!(InstallImage(&Source, &Target).is_err());
        drop(Locked);
        assert_eq!(std::fs::read(&Target).unwrap(), b"First version");
        InstallImage(&Source, &Target).unwrap();
        assert_eq!(std::fs::read(&Target).unwrap(), b"Second version");
        InstallImage(&Target, &Target).unwrap();
        assert_eq!(std::fs::read(&Target).unwrap(), b"Second version");
        std::fs::remove_file(Source).unwrap();
        std::fs::remove_file(Target).unwrap();
        std::fs::remove_dir(Directory.join("Installed")).unwrap();
        std::fs::remove_dir(Directory).unwrap();
    }
    #[test]
    fn StartupRegistrationOnlyTouchesItsNamedValue() {
        let Subkey = format!("Software\\PulseClick\\Tests-{}", std::process::id());
        let Exe = Path::new("C:\\A folder\\PulseClick.exe");
        SetAutoStart(&Subkey, Exe, true).unwrap();
        let mut Buffer = vec![0u16; 1024];
        let mut N = (Buffer.len() * 2) as u32;
        unsafe {
            assert_eq!(
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    Wide(&Subkey).as_ptr(),
                    Wide("PulseClick").as_ptr(),
                    RRF_RT_REG_SZ,
                    null_mut(),
                    Buffer.as_mut_ptr().cast(),
                    &mut N
                ),
                0
            );
        }
        assert!(String::from_utf16_lossy(&Buffer[..N as usize / 2 - 1])
            .starts_with("\"C:\\A folder\\PulseClick.exe\" --autostart"));
        SetAutoStart(&Subkey, Exe, false).unwrap();
        unsafe {
            RegDeleteKeyW(HKEY_CURRENT_USER, Wide(&Subkey).as_ptr());
        }
    }
    #[test]
    fn ShortcutCreationIsNativeAndDoesNotLaunchAnything() {
        let Directory =
            std::env::temp_dir().join(format!("PulseClick-ShortcutTest-{}", std::process::id()));
        let Link = Directory.join("Test.lnk");
        Shortcut(&Link, &std::env::current_exe().unwrap()).unwrap();
        let Bytes = std::fs::read(&Link).unwrap();
        assert!(Bytes.len() > 76);
        assert_eq!(&Bytes[..4], &76u32.to_le_bytes());
        std::fs::remove_file(Link).unwrap();
        std::fs::remove_dir(Directory).unwrap();
    }
}
