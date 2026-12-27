//! A service stores only a random reference. Bind each Windows credential to
//! the exact request endpoint, so editing a profile cannot redirect its key.
use crate::plugins::Res;
use std::ptr::null_mut;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{GetLastError, ERROR_NOT_FOUND},
        Security::Credentials::*,
    },
};
use zeroize::{Zeroize, Zeroizing};

pub const MISSING: &str = "请在「服务 → 编辑」填写 API Key 并保存。";

fn target(id: &str) -> Res<Vec<u16>> {
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(MISSING.into());
    }
    Ok(format!("Klang/Translation/{id}\0").encode_utf16().collect())
}

pub fn save(endpoint: &str, secret: &str) -> Res<String> {
    let key = secret.trim();
    if key.is_empty()
        || !key.bytes().all(|b| b.is_ascii_graphic())
        || endpoint.contains(['\n', '\r'])
    {
        return Err("API Key 格式无效，请检查是否含空格或换行。".into());
    }
    let id = format!(
        "{:032x}",
        windows::core::GUID::new()
            .map_err(|_| "无法创建凭据标识")?
            .to_u128()
    );
    let name = target(&id)?;
    let mut data = Zeroizing::new(format!("{endpoint}\n{key}").into_bytes());
    if data.len() > 2560 {
        return Err("接口地址或密钥过长".into());
    }
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: name.as_ptr().cast_mut(),
        UserName: w!("Klang").cast_mut(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        CredentialBlob: data.as_mut_ptr(),
        CredentialBlobSize: data.len() as u32,
        ..Default::default()
    };
    if unsafe { CredWriteW(&c, 0) } == 0 {
        return Err("无法写入 Windows 凭据管理器，原配置未更改。".into());
    }
    Ok(id)
}

pub fn read(id: &str, endpoint: &str) -> Res<Zeroizing<String>> {
    let name = target(id)?;
    let mut ptr = null_mut();
    let mut data = Zeroizing::new(Vec::new());
    unsafe {
        if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) == 0 {
            return Err(MISSING.into());
        }
        let c = &*ptr;
        if !c.CredentialBlob.is_null() && c.CredentialBlobSize > 0 {
            let bytes =
                std::slice::from_raw_parts_mut(c.CredentialBlob, c.CredentialBlobSize as usize);
            data.extend_from_slice(bytes);
            bytes.zeroize();
        }
        CredFree(ptr.cast());
    }
    let (saved, key) = std::str::from_utf8(&data)
        .ok()
        .and_then(|s| s.split_once('\n'))
        .ok_or(MISSING)?;
    if saved != endpoint {
        return Err("接口地址已更改，请重新输入 API Key。".into());
    }
    if key.is_empty() {
        return Err(MISSING.into());
    }
    Ok(Zeroizing::new(key.to_owned()))
}

pub fn delete(id: &str) -> Res<()> {
    let name = target(id)?;
    unsafe {
        if CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) == 0
            && GetLastError() != ERROR_NOT_FOUND
        {
            return Err("请在 Windows 凭据管理器检查旧的 Klang 翻译凭据。".into());
        }
    }
    Ok(())
}
