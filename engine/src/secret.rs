//! The AI server's API key, kept in Windows Credential Manager instead of
//! `preferences.json`. Credential Manager encrypts it for the signed-in
//! Windows user, so other users and copied settings files never see it.
//! Studio and Classic share the one entry.

/// Where a secret lives. Tests use an in-memory store; the app uses Windows.
pub trait Store {
    fn get(&self) -> Result<Option<String>, String>;
    fn set(&self, value: &str) -> Result<(), String>;
    fn delete(&self) -> Result<(), String>;
}

/// The API key's entry in Windows Credential Manager ("Aletheia AI key").
pub struct Credential { target: &'static str }

pub const AI_KEY: Credential = Credential { target: "Aletheia/ai_key" };

#[cfg(windows)]
mod win {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{ERROR_NOT_FOUND, FILETIME};
    use windows::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };

    fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() }
    fn missing(error: &windows::core::Error) -> bool { error.code() == ERROR_NOT_FOUND.to_hresult() }

    pub fn read(target: &str) -> Result<Option<String>, String> {
        let name = wide(target);
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        match unsafe { CredReadW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, 0, &mut found) } {
            Ok(()) => {
                let value = unsafe {
                    let cred = &*found;
                    let bytes = std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
                    let units: Vec<u16> = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
                    String::from_utf16(&units)
                };
                unsafe { CredFree(found as *const _) };
                value.map(Some).map_err(|_| "The saved API key could not be read.".into())
            }
            Err(error) if missing(&error) => Ok(None),
            Err(error) => Err(format!("Windows Credential Manager could not read the API key: {error}")),
        }
    }

    pub fn write(target: &str, value: &str) -> Result<(), String> {
        let mut name = wide(target);
        let mut user = wide("Aletheia");
        let mut blob: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let cred = CREDENTIALW {
            Flags: CRED_FLAGS(0),
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(name.as_mut_ptr()),
            Comment: PWSTR::null(),
            LastWritten: FILETIME::default(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: PWSTR::null(),
            UserName: PWSTR(user.as_mut_ptr()),
        };
        let result = unsafe { CredWriteW(&cred, 0) };
        blob.fill(0);
        result.map_err(|error| format!("Windows Credential Manager could not save the API key: {error}"))
    }

    pub fn delete(target: &str) -> Result<(), String> {
        let name = wide(target);
        match unsafe { CredDeleteW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, 0) } {
            Ok(()) => Ok(()),
            Err(error) if missing(&error) => Ok(()),
            Err(error) => Err(format!("Windows Credential Manager could not remove the API key: {error}")),
        }
    }
}

#[cfg(windows)]
impl Store for Credential {
    fn get(&self) -> Result<Option<String>, String> { win::read(self.target) }
    fn set(&self, value: &str) -> Result<(), String> { win::write(self.target, value) }
    fn delete(&self) -> Result<(), String> { win::delete(self.target) }
}

/// Elsewhere (CI on Linux), keys stay in memory for this run only.
#[cfg(not(windows))]
impl Store for Credential {
    fn get(&self) -> Result<Option<String>, String> { Ok(MEMORY.lock().unwrap().clone()) }
    fn set(&self, value: &str) -> Result<(), String> { *MEMORY.lock().unwrap() = Some(value.into()); Ok(()) }
    fn delete(&self) -> Result<(), String> { *MEMORY.lock().unwrap() = None; Ok(()) }
}
#[cfg(not(windows))]
static MEMORY: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Saves `key` (an empty key removes the entry).
pub fn save_key(store: &dyn Store, key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() { store.delete() } else { store.set(key) }
}

/// The key to use: a plain-text key still in the settings file wins (it is
/// newer, typed into an older build or Classic) and is moved into the store;
/// `moved` tells the caller to rewrite the file without it. If the move
/// fails, the plain-text key is still used and left where it is.
pub fn resolve_key(store: &dyn Store, in_file: &str) -> (String, bool) {
    let in_file = in_file.trim();
    if !in_file.is_empty() {
        let moved = store.set(in_file).is_ok();
        return (in_file.to_owned(), moved);
    }
    (store.get().ok().flatten().unwrap_or_default(), false)
}

#[cfg(test)]
pub struct MemoryStore(pub std::cell::RefCell<Option<String>>, pub bool);
#[cfg(test)]
impl Store for MemoryStore {
    fn get(&self) -> Result<Option<String>, String> { Ok(self.0.borrow().clone()) }
    fn set(&self, value: &str) -> Result<(), String> {
        if self.1 { return Err("locked".into()); }
        *self.0.borrow_mut() = Some(value.into()); Ok(())
    }
    fn delete(&self) -> Result<(), String> { *self.0.borrow_mut() = None; Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_keys_move_into_the_store_once() {
        let store = MemoryStore(Default::default(), false);
        assert_eq!(resolve_key(&store, " sk-old "), ("sk-old".into(), true));
        assert_eq!(store.get().unwrap().as_deref(), Some("sk-old"));
        assert_eq!(resolve_key(&store, ""), ("sk-old".into(), false));
        save_key(&store, "").unwrap();
        assert_eq!(resolve_key(&store, ""), (String::new(), false));
    }

    #[test]
    fn a_failed_move_keeps_the_plain_text_key_working() {
        let store = MemoryStore(Default::default(), true);
        assert_eq!(resolve_key(&store, "sk-old"), ("sk-old".into(), false));
    }

    /// Writes, reads and removes a real Credential Manager entry.
    #[cfg(windows)]
    #[test]
    fn windows_credential_round_trip() {
        let test = Credential { target: "Aletheia/test-key-round-trip" };
        save_key(&test, "sk-tëst-ключ").unwrap();
        assert_eq!(test.get().unwrap().as_deref(), Some("sk-tëst-ключ"));
        save_key(&test, "  ").unwrap();
        assert_eq!(test.get().unwrap(), None);
        test.delete().unwrap();
    }
}
