use std::{fs, path::PathBuf, process::Command};

const FILES: [(&str, &[u8]); 5] = [
    ("adb.exe", include_bytes!("../assets/adb.exe")),
    ("AdbWinApi.dll", include_bytes!("../assets/AdbWinApi.dll")),
    ("AdbWinUsbApi.dll", include_bytes!("../assets/AdbWinUsbApi.dll")),
    ("NOTICE.txt", include_bytes!("../assets/NOTICE.txt")),
    ("icons.dex", include_bytes!("../assets/classes.dex")),
];

pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())).join("AndroidDebloater")
}

pub fn setup() {
    let _ = fs::create_dir_all(dir());
    for (name, data) in FILES {
        let _ = fs::write(dir().join(name), data); // fails harmlessly if adb is running
    }
}

pub fn run(args: &[&str]) -> Result<String, String> {
    let mut c = Command::new(dir().join("adb.exe"));
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    let o = c.output().map_err(|e| e.to_string())?;
    let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    if o.status.success() { Ok(text) } else { Err(text) }
}
