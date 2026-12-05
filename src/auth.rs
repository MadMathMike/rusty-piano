pub struct Credentials {
    pub username: String,
    // TODO: consider wrapping this in "secret" so we don't accidentally log it anywhere
    pub password: String,
}

// TODO: do we actually need this struct?
pub struct OAuthToken(pub String);

impl From<String> for OAuthToken {
    fn from(value: String) -> Self {
        OAuthToken(value)
    }
}
