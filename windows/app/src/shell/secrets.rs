//! Gmail 的应用专用密码。存在 Windows 的“凭据管理器”里，由系统加密，只有这个 Windows 账户读得到。
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::*;
use windows::core::*;

pub fn name(account: &str) -> HSTRING {
    // 演练用另一个名字，不碰真的那份；同时演着的几份也不混在一起
    #[cfg(feature = "rehearse")]
    return HSTRING::from(format!("Mio.Try {}:{account}", super::system::folder().file_name().unwrap_or_default().display()));
    #[cfg(not(feature = "rehearse"))]
    HSTRING::from(format!("Mio:{account}"))
}

pub fn read(account: &str) -> Option<String> {
    unsafe {
        let mut found = std::ptr::null_mut();
        // 别的程序正在存密码时，系统会谎称没有，过一会儿就好
        let mut tries = 0;
        while let Err(e) = CredReadW(&name(account), CRED_TYPE_GENERIC, None, &mut found) {
            if tries == 4 {
                if e.code() != ERROR_NOT_FOUND.to_hresult() { super::log(&e); }
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(60));
            tries += 1;
        }
        let c = &*found;
        let words = String::from_utf8(std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()).ok();
        CredFree(found.cast());
        words
    }
}

pub fn save(account: &str, password: &str) -> Result<()> {
    #[cfg(feature = "rehearse")]
    super::rehearse::broken("secret")?;
    let (target, user, mut words) = (name(account), HSTRING::from(account), password.as_bytes().to_vec());
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_ptr().cast_mut()),
        UserName: PWSTR(user.as_ptr().cast_mut()),
        CredentialBlobSize: words.len() as u32,
        CredentialBlob: words.as_mut_ptr(),
        // 只留在这台电脑上，不跟着账户漫游
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&c, 0) }
}

/// 本来就没有也算删掉了
pub fn delete(account: &str) -> bool {
    #[cfg(feature = "rehearse")]
    if super::rehearse::broken("secret").is_err() { return false; }
    unsafe { CredDeleteW(&name(account), CRED_TYPE_GENERIC, None) }.map_or_else(|e| e.code() == ERROR_NOT_FOUND.to_hresult(), |()| true)
}

/// 卸载时，存过的都删掉
pub fn erase() {
    unsafe {
        let (mut n, mut all) = (0, std::ptr::null_mut());
        if CredEnumerateW(&name("*"), None, &mut n, &mut all).is_err() { return; }
        for c in std::slice::from_raw_parts(all, n as usize) { let _ = CredDeleteW((**c).TargetName, CRED_TYPE_GENERIC, None); }
        CredFree(all.cast());
    }
}
