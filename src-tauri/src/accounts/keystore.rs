use keyring::Entry;

const SERVICE: &str = "mailapp.gmail";

pub fn save_token(email: &str, token_json: &str) -> anyhow::Result<()> {
    Entry::new(SERVICE, email)?.set_password(token_json)?;
    Ok(())
}

pub fn load_token(email: &str) -> anyhow::Result<Option<String>> {
    match Entry::new(SERVICE, email)?.get_password() {
        Ok(v) => Ok(Some(v)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn delete_token(email: &str) -> anyhow::Result<()> {
    match Entry::new(SERVICE, email)?.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}
