use keyring::Entry;
use keyring::Result;

const SERVICE: &str = "rusty-piano";

pub fn store(key: &'static str, secret: &str) -> Result<()> {
    let entry = Entry::new(SERVICE, key)?;
    entry.set_password(secret)?;
    Ok(())
}

pub fn retrieve(key: &'static str) -> Result<String> {
    let entry = Entry::new(SERVICE, key)?;
    let password = entry.get_password()?;
    Ok(password)
}
