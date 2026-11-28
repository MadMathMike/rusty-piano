use anyhow::Result;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};

mod auth;

pub struct RefreshToken(String);

impl AsRef<str> for RefreshToken {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

pub struct BandcampClient {
    client: Client,
    access_token: String,
    refresh_token: String,
}

// TODO: the init methods, from_credentials and from_refresh_token, ought to be async operations
// Figure out how to adjust app architecture to support that
impl BandcampClient {
    pub fn refresh_token(&self) -> &str {
        &self.refresh_token
    }

    pub fn from_credentials(username: &str, password: &str) -> Result<(Self, RefreshToken)> {
        let (client, tokens) = auth::from_credentials(username, password)?;

        Ok((
            Self {
                client,
                access_token: tokens.access_token,
                refresh_token: tokens.refresh_token.clone(),
            },
            RefreshToken(tokens.refresh_token),
        ))
    }

    pub fn from_refresh_token(refresh_token: &str) -> Result<(Self, RefreshToken)> {
        let (client, tokens) = auth::from_refresh_token(refresh_token)?;

        Ok((
            Self {
                client,
                access_token: tokens.access_token,
                refresh_token: tokens.refresh_token.clone(),
            },
            RefreshToken(tokens.refresh_token),
        ))
    }

    // To be used primarily when a download location is no longer valid
    // or when refreshing the collection fails (not sure when this will happen)
    pub fn refresh(&mut self) -> Result<()> {
        todo!()
    }

    // TODO: would be fun to turn this into an iter, maybe an async iter
    pub fn get_collection(&self, page_size: usize) -> Result<Vec<Item>> {
        let mut offset = String::new();
        let mut items: Vec<Item> = Vec::new();
        loop {
            let response = self.get_collection_page(page_size, &offset)?;
            let token = response
                .items
                .last()
                .map_or(String::new(), |i| i.token.clone());
            items.extend(response.items);
            if token.is_empty() {
                break;
            }
            offset = token;
        }
        Ok(items)
    }

    // Note: offset param used for paging
    fn get_collection_page(&self, page_size: usize, offset: &str) -> Result<CollectionResponse> {
        let mut query = vec![
            ("page_size", page_size.to_string()),
            ("tralbum_type", "a".to_owned()),
            ("enc", "alac".to_owned()),
        ];
        if !offset.is_empty() {
            query.push(("offset", offset.to_owned()));
        }

        // Question: what does this endpoint return when the access token is invalid and/or expired?
        let collection_response = self
            .client
            .get("https://bandcamp.com/api/collectionsync/1/collection")
            .query(&query)
            .bearer_auth(self.access_token.clone())
            .send()?;

        Ok(collection_response.json::<CollectionResponse>()?)
    }
}

#[derive(Debug, Deserialize)]
pub struct CollectionResponse {
    pub items: Vec<Item>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Item {
    pub tralbum_type: String,
    pub tralbum_id: u32,
    pub sale_item_type: String,
    pub title: String,
    pub tracks: Vec<Track>,
    pub band_info: BandInfo,
    pub token: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Track {
    pub track_id: u32,
    pub title: String,
    pub hq_audio_url: String,
    pub track_number: u8,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct BandInfo {
    pub band_id: u32,
    pub name: String,
    pub bio: String,
    pub page_url: String,
}
