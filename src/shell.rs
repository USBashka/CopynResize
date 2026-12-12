use crate::locale::tr;
use crate::{
    codec::Apartment,
    model::{photo, FORMATS},
};
use std::{
    cell::RefCell,
    ffi::c_void,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
use windows::{
    core::{implement, w, Error, IUnknown, Interface, Ref, Result, BOOL, GUID, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        System::{Com::*, Registry::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

const CLSID: GUID = GUID::from_u128(0xa082d007_a3d8_44e6_90d5_78d8b39800f1);
const DIRECTORY: &str = r"Software\Classes\Directory\shell\CopynResize";
fn class() -> String {
    format!(r"Software\Classes\CLSID\{{{CLSID:?}}}")
}
fn verb(ext: &str) -> String {
    format!(r"Software\Classes\SystemFileAssociations\.{ext}\shell\CopynResize")
}

fn write(key: &str, name: &str, value: &str) -> Result<()> {
    let v = HSTRING::from(value);
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(v.as_ptr().cast()),
            (v.len() as u32 + 1) * 2,
        )
        .ok()
    }
}
fn read(key: &str, name: &str) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
        .ok()
        .ok()?;
    }
    Some(String::from_utf16_lossy(
        &buf[..(len as usize / 2).saturating_sub(1)],
    ))
}
fn remove(key: &str) -> Result<()> {
    let code = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) };
    match code {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
        _ => code.ok(),
    }
}
fn exe() -> Result<String> {
    let path = std::env::current_exe().map_err(|_| Error::from(E_FAIL))?;
    Ok(format!("\"{}\"", path.display()))
}
pub fn installed() -> bool {
    exe().is_ok_and(|s| {
        read(&format!(r"{DIRECTORY}\command"), "")
            .is_some_and(|v| v == format!("{s} --folder \"%1\""))
    })
}
fn install() -> Result<()> {
    let path = exe()?;
    let icon = format!("{path},0");
    let id = format!("{{{CLSID:?}}}");
    write(
        &format!(r"{}\LocalServer32", class()),
        "",
        &format!("{path} --selection"),
    )?;
    for ext in FORMATS {
        let v = verb(ext);
        write(&v, "", tr("Сжать в CopynResize"))?;
        write(&v, "Icon", &icon)?;
        write(&v, "MultiSelectModel", "Player")?;
        write(&format!(r"{v}\command"), "DelegateExecute", &id)?;
    }
    write(DIRECTORY, "", tr("Копировать и сжать в CopynResize"))?;
    write(DIRECTORY, "Icon", &icon)?;
    write(DIRECTORY, "MultiSelectModel", "Single")?;
    write(
        &format!(r"{DIRECTORY}\command"),
        "",
        &format!("{path} --folder \"%1\""),
    )?;
    Ok(())
}
pub fn register(enable: bool) -> Result<()> {
    if enable {
        install()?;
    } else {
        for ext in FORMATS {
            remove(&verb(ext))?;
        }
        remove(DIRECTORY)?;
        remove(&class())?;
    }
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED,
            SHCNF_IDLIST | SHCNF_FLUSHNOWAIT,
            None,
            None,
        );
    }
    Ok(())
}

pub fn message(text: &str) {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            w!("CopynResize"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn paths(array: &IShellItemArray) -> Result<Vec<PathBuf>> {
    unsafe {
        let mut files = Vec::new();
        for n in 0..array.GetCount()? {
            let item = array.GetItemAt(n)?;
            let raw = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast()));
            let path = PathBuf::from(path?);
            if !photo(&path) {
                return Err(Error::new(E_INVALIDARG, tr("Выберите только фотографии.")));
            }
            files.push(path);
        }
        if files.is_empty() {
            return Err(E_INVALIDARG.into());
        }
        Ok(files)
    }
}

pub fn select_files(owner: HWND) -> Result<Option<Vec<PathBuf>>> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetOptions(
            d.GetOptions()?
                | FOS_FORCEFILESYSTEM
                | FOS_ALLOWMULTISELECT
                | FOS_FILEMUSTEXIST
                | FOS_DONTADDTORECENT,
        )?;
        d.SetTitle(&HSTRING::from(tr("Выберите фотографии")))?;
        let photos_label = HSTRING::from(tr("Фотографии"));
        let extensions = HSTRING::from(
            FORMATS
                .iter()
                .map(|e| format!("*.{e}"))
                .collect::<Vec<_>>()
                .join(";"),
        );
        d.SetFileTypes(&[Common::COMDLG_FILTERSPEC {
            pszName: PCWSTR(photos_label.as_ptr()),
            pszSpec: PCWSTR(extensions.as_ptr()),
        }])?;
        match d.Show(Some(owner)) {
            Err(e) if e.code() == windows::core::HRESULT::from_win32(ERROR_CANCELLED.0) => Ok(None),
            Err(e) => Err(e),
            Ok(()) => Ok(Some(paths(&d.GetResults()?)?)),
        }
    }
}

pub const DONATE_URL:&str="https://app.lava.top/products/b468e68b-24e5-4232-b08c-dc0757444045/1f17014a-e492-4ff1-bfad-8a2d4a56742e";
pub fn donate(owner: HWND) -> bool {
    unsafe {
        (ShellExecuteW(
            Some(owner),
            w!("open"),
            &HSTRING::from(DONATE_URL),
            None,
            None,
            SW_SHOWNORMAL,
        )
        .0 as isize)
            > 32
    }
}

pub fn play_sound() {
    unsafe {
        let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONINFORMATION);
    }
}

pub fn refresh_labels() -> Result<()> {
    if installed() {
        write(DIRECTORY, "", tr("Копировать и сжать в CopynResize"))?;
        for ext in FORMATS {
            write(&verb(ext), "", tr("Сжать в CopynResize"))?;
        }
        unsafe {
            SHChangeNotify(
                SHCNE_ASSOCCHANGED,
                SHCNF_IDLIST | SHCNF_FLUSHNOWAIT,
                None,
                None,
            );
        }
    }
    Ok(())
}
pub fn reveal(path: &Path) {
    // Use the system folder verb only after an explicit click on the result.
    let path = HSTRING::from(path.as_os_str());
    unsafe {
        ShellExecuteW(None, w!("open"), &path, None, None, SW_SHOWNORMAL);
    }
}

// A single-use out-of-process command. Explorer sends the precise IShellItemArray;
// nothing is injected into Explorer and no server is left running between sessions.
type Batch = Rc<RefCell<Option<Vec<PathBuf>>>>;
#[implement(IClassFactory)]
struct Factory(Batch);
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> Result<()> {
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let object: IExecuteCommand = Command {
            selection: RefCell::new(None),
            batch: self.0.clone(),
        }
        .into();
        unsafe { object.query(iid, out).ok() }
    }
    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

#[implement(IExecuteCommand, IObjectWithSelection)]
struct Command {
    selection: RefCell<Option<IShellItemArray>>,
    batch: Batch,
}
impl IObjectWithSelection_Impl for Command_Impl {
    fn SetSelection(&self, items: Ref<IShellItemArray>) -> Result<()> {
        self.selection.replace(items.cloned());
        Ok(())
    }
    fn GetSelection(&self, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        let selection = self.selection.borrow();
        unsafe {
            selection
                .as_ref()
                .ok_or_else(|| Error::from(E_FAIL))?
                .query(iid, out)
                .ok()
        }
    }
}
impl IExecuteCommand_Impl for Command_Impl {
    fn SetKeyState(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn SetParameters(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn SetPosition(&self, _: &POINT) -> Result<()> {
        Ok(())
    }
    fn SetShowWindow(&self, _: i32) -> Result<()> {
        Ok(())
    }
    fn SetNoShowUI(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn SetDirectory(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn Execute(&self) -> Result<()> {
        let items = self
            .selection
            .borrow()
            .clone()
            .ok_or_else(|| Error::from(E_INVALIDARG))?;
        let files = paths(&items)?;
        self.batch.replace(Some(files));
        Ok(())
    }
}

pub fn receive_selection() -> Result<Option<Vec<PathBuf>>> {
    let _com = Apartment::start(COINIT_APARTMENTTHREADED)?;
    let result = Batch::default();
    let factory: IClassFactory = Factory(result.clone()).into();
    unsafe {
        let cookie =
            CoRegisterClassObject(&CLSID, &factory, CLSCTX_LOCAL_SERVER, REGCLS_SINGLEUSE)?;
        let timer = SetTimer(None, 0, 50, None);
        let mut msg = MSG::default();
        let start = Instant::now();
        while timer != 0 && result.borrow().is_none() && start.elapsed() < Duration::from_secs(30) {
            if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = KillTimer(None, timer);
        let _ = CoRevokeClassObject(cookie);
    }
    Ok(result.take())
}
