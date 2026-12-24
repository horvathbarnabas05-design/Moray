//! Installs this very program for the current user, and removes it again.
//! No administrator rights are needed, and the browsing data is left alone.

use std::{
    env,
    error::Error,
    fs::{self, File},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

use windows::{
    Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        Storage::EnhancedStorage::PKEY_AppUserModel_ID,
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                IPersistFile, StructuredStorage::PROPVARIANT,
            },
            Registry::{HKEY_CURRENT_USER, RegDeleteTreeW},
            Threading::CREATE_NO_WINDOW,
        },
        UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore, ShellLink},
    },
    core::{HSTRING, Interface},
};

use crate::default_browser;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Windows lists the program in Settings by this key.
const LISTING: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Hellbender";

fn folder(variable: &str, rest: &str) -> Result<PathBuf> {
    Ok(PathBuf::from(env::var_os(variable).ok_or(format!("{variable} is not set"))?).join(rest))
}

fn program_dir() -> Result<PathBuf> {
    folder("LOCALAPPDATA", r"Programs\Hellbender")
}

fn shortcut() -> Result<PathBuf> {
    folder("APPDATA", r"Microsoft\Windows\Start Menu\Programs\Hellbender.lnk")
}

fn app_shortcut(name: &str) -> Result<PathBuf> {
    folder("APPDATA", &format!(r"Microsoft\Windows\Start Menu\Programs\Hellbender alkalmazások\{name}.lnk"))
}

/// The installer is this program under another name, such as "hellbender-setup (1).exe".
pub fn is_setup(exe: &Path) -> bool {
    exe.file_stem().is_some_and(|name| name.to_string_lossy().to_lowercase().contains("setup"))
}

/// Whether the main window is open; it holds this lock.
pub fn is_running(data: &Path) -> bool {
    File::options().write(true).open(data.join("session.lock")).is_ok_and(|file| file.try_lock().is_err())
}

/// Returns the installed program. Also serves as the update: it replaces an older one.
pub fn install() -> Result<PathBuf> {
    let (dir, from) = (program_dir()?, env::current_exe()?);
    let exe = dir.join("hellbender.exe");
    fs::create_dir_all(&dir)?;
    if from != exe {
        // Whole or not at all: a half-written program would not start.
        let new = dir.join("hellbender.new");
        fs::write(&new, fs::read(from)?)?;
        fs::rename(new, &exe)?;
    }
    create_shortcut(&shortcut()?, &exe, None)?;
    let path = exe.display();
    for (name, text) in [
        ("DisplayName", "Hellbender".into()),
        ("DisplayVersion", env!("CARGO_PKG_VERSION").into()),
        ("DisplayIcon", format!("{path},0")),
        ("Publisher", "horvathbarnabas05-design".into()),
        ("InstallLocation", dir.display().to_string()),
        ("UninstallString", format!("\"{path}\" --uninstall")),
    ] {
        default_browser::set(LISTING, name, &text)?;
    }
    default_browser::register(&exe)?;
    Ok(exe)
}

/// For a site with a window of its own: `arguments` open it, and `id` is that of its process.
pub fn create_app_shortcut(name: &str, arguments: &str, icon: &Path, id: &str) -> Result<()> {
    create_shortcut(&app_shortcut(name)?, &env::current_exe()?, Some((arguments, icon, id)))
}

pub fn remove_app_shortcut(name: &str) -> Result<()> {
    let file = app_shortcut(name)?;
    remove_if_there(&file)?;
    if let Some(folder) = file.parent() {
        let _ = fs::remove_dir(folder); // fails while other apps are in it
    }
    Ok(())
}

fn remove_if_there(file: &Path) -> std::io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn create_shortcut(file: &Path, exe: &Path, app: Option<(&str, &Path, &str)>) -> Result<()> {
    fs::create_dir_all(file.parent().ok_or("no Start menu folder")?)?;
    // SAFETY: COM is initialized on this thread first, and every string outlives its call.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?; // the browser has done it already, which is fine
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe))?;
        if let Some((arguments, icon, id)) = app {
            link.SetArguments(&HSTRING::from(arguments))?;
            link.SetIconLocation(&HSTRING::from(icon), 0)?;
            let properties = link.cast::<IPropertyStore>()?;
            properties.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(id))?;
            properties.Commit()?;
        } else {
            link.SetDescription(&HSTRING::from("Könnyű böngésző alvó fülekkel"))?;
        }
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(file), true)?;
    }
    Ok(())
}

pub fn uninstall() -> Result<()> {
    remove_if_there(&shortcut()?)?;
    default_browser::unregister()?;
    // SAFETY: the string is null-terminated and outlives the call.
    let result = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(LISTING)) };
    if result != ERROR_FILE_NOT_FOUND {
        result.ok()?;
    }
    // A running program cannot delete its own file, so leave that to a command that
    // waits two seconds. It removes our file, and the folder only if that is empty.
    let windows = folder("SystemRoot", "System32")?;
    Command::new(windows.join("cmd.exe"))
        .raw_arg(r#"/d /c ping -n 3 127.0.0.1 >nul & del "%HELLBENDER_DIR%\hellbender.exe" & rmdir "%HELLBENDER_DIR%""#)
        .env("HELLBENDER_DIR", program_dir()?)
        .current_dir(windows)
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_setup_file_installs() {
        assert!(is_setup(Path::new(r"C:\Downloads\Hellbender-Setup (1).exe")));
        assert!(!is_setup(Path::new(r"C:\setup\hellbender.exe")));
    }
}
