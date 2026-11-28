use anyhow::Result;
use reqwest::{
    StatusCode,
    blocking::{Body, Client},
    header::{HeaderMap, HeaderValue, USER_AGENT},
};
use serde::Deserialize;
use std::fmt::Display;
use thiserror::Error;

// https://github.com/Metalnem/bandcamp-downloader
// https://mijailovic.net/2024/04/04/bandcamp-auth/
static X_BANDCAMP_DM: &str = "X-Bandcamp-Dm";
const BANDCAMP_CLIENT_ID: &str = "134";
const BANDCAMP_CLIENT_SECRET: &str = "1myK12VeCL3dWl9o/ncV2VyUUbOJuNPVJK6bZZJxHvk=";

fn build_default_client() -> Result<Client> {
    let mut default_headers = HeaderMap::default();
    default_headers.append(USER_AGENT, HeaderValue::from_static("rusty-piano/0.1"));
    default_headers.append(
        "X-Requested-With",
        HeaderValue::from_static("com.bandcamp.android"),
    );

    let client = Client::builder()
        .cookie_store(true)
        .default_headers(default_headers)
        .build()?;

    Ok(client)
}

pub fn from_credentials(username: &str, password: &str) -> Result<(Client, OAuthResponse)> {
    let client = build_default_client()?;

    let oauth_response = login(&client, username, password)?;

    Ok((client, oauth_response))
}

pub fn from_refresh_token(refresh_token: &str) -> Result<(Client, OAuthResponse)> {
    let client = build_default_client()?;

    let params = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", BANDCAMP_CLIENT_ID),
        ("client_secret", BANDCAMP_CLIENT_SECRET),
    ];

    let response = client
        .post("https://bandcamp.com/oauth_token")
        .form(&params)
        .send()?;

    let status = response.status();
    let response_body = response.text()?;

    if !status.is_success() {
        anyhow::bail!("refresh token request failed with {status}: {response_body}");
    }

    // TODO: the error response format for /oauth_token is unverified. Until it
    // is, any body that doesn't match the known success shape is reported raw.
    let oauth_response = serde_json::from_str::<OAuthResponse>(&response_body)
        .map_err(|e| anyhow::anyhow!("unexpected refresh token response ({e}): {response_body}"))?;

    Ok((client, oauth_response))
}

fn login(client: &Client, username: &str, password: &str) -> Result<OAuthResponse> {
    let params = [
        ("username", username),
        ("password", password),
        ("grant_type", "password"),
        ("client_id", BANDCAMP_CLIENT_ID),
        ("client_secret", BANDCAMP_CLIENT_SECRET),
    ];

    let mut login_request = client
        .post("https://bandcamp.com/oauth_login")
        .form(&params)
        .build()?;

    let login_request_clone = login_request.try_clone().unwrap();
    let body_bytes = login_request_clone.body().unwrap().as_bytes().unwrap();

    let hashed_body = crypto::hmac_sha1_from_bytes_as_hex("dtmfa", body_bytes);
    let x_bandcamp_dm = HeaderValue::from_str(&hashed_body)?;

    login_request
        .headers_mut()
        .append(X_BANDCAMP_DM, x_bandcamp_dm);

    let login_response = client.execute(login_request)?;

    assert_eq!(StatusCode::IM_A_TEAPOT, login_response.status());

    let x_bandcamp_dm_header = login_response.headers().get(X_BANDCAMP_DM).unwrap();
    let x_bandcamp_dm = x_bandcamp_dm_header.to_str()?;
    let last_char = x_bandcamp_dm.chars().rev().take(1).collect::<String>();
    let i = usize::from_str_radix(&last_char, 16)?;
    let ith_char = x_bandcamp_dm.chars().nth(i).unwrap();
    let algorithm = usize::from_str_radix(&String::from(ith_char), 16)?;
    assert_eq!(1, algorithm);

    let mut to_hash = String::with_capacity(38);
    to_hash.push_str(&x_bandcamp_dm[0..19]);
    to_hash.push_str(&x_bandcamp_dm[22..]);

    let mut login_request = client
        .post("https://bandcamp.com/oauth_login")
        .form(&params)
        .build()?;

    let body_bytes = login_request
        .try_clone()
        .and_then(|req| req.body().and_then(Body::as_bytes).map(<[u8]>::to_vec))
        .unwrap();

    let body_string = String::from_utf8(body_bytes)?;
    to_hash.push_str(&body_string);

    let hashed_body = crypto::hmac_sha1_as_hex("dtmfa", &to_hash);
    let x_bandcamp_dm = HeaderValue::from_str(&hashed_body)?;

    login_request
        .headers_mut()
        .append(X_BANDCAMP_DM, x_bandcamp_dm);

    let login_response = client.execute(login_request)?;

    assert_eq!(login_response.status(), StatusCode::OK);

    let response_body = login_response.text()?;

    if response_body.contains("error") {
        // Examples:
        // {"error":"emailVerificationRequired","error_description":"Please first re-verify your account using the link we just emailed to you."}
        // {"error":"nameNoMatch","error_description":"Unknown username or email"}
        Result::Err(serde_json::from_str::<LoginErrorResponse>(&response_body)?.into())
    } else {
        Ok(serde_json::from_str::<OAuthResponse>(&response_body)?)
    }
}

#[derive(Debug, Deserialize)]
pub struct OAuthResponse {
    // pub ok: bool,
    pub access_token: String,
    // pub token_type: String,
    // pub expires_in: u32,
    pub refresh_token: String,
}

#[derive(Debug, Deserialize, Error)]
pub struct LoginErrorResponse {
    pub error: String,
    pub error_description: String,
}

impl Display for LoginErrorResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} - {}", self.error, self.error_description)
    }
}

mod crypto {
    use hmac::{Hmac, Mac};
    use sha1::Sha1;

    pub fn hmac_sha1_as_hex(key: &str, input: &str) -> String {
        hmac_sha1_from_bytes_as_hex(key, input.as_bytes())
    }

    pub fn hmac_sha1_from_bytes_as_hex(key: &str, input: &[u8]) -> String {
        // The hmac-sha1 crate recommended using the sha1 and hmac crates directly:
        let mut hasher: Hmac<Sha1> =
            Mac::new_from_slice(key.as_bytes()).expect("HMAC algoritms can take keys of any size");
        hasher.update(input);
        let hmac: [u8; 20] = hasher.finalize().into_bytes().into();

        hex::encode(hmac)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn test_sha1_hex() {
            let key = "dtmfa";
            let input = "grant_type=password&username=&password=&client_id=134&client_secret=1myK12VeCL3dWl9o%2FncV2VyUUbOJuNPVJK6bZZJxHvk%3D";

            let hash = hmac_sha1_as_hex(key, input);

            assert_eq!(hash, "09a83c762449f224f79ee514b9f3202b5798de10");
        }
    }
}
