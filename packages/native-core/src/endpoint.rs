use crate::Error;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

pub const JOIN_PATH: &str = "/join";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Endpoint(Url);

impl Endpoint {
    pub fn parse(value: &str) -> Result<Self, Error> {
        if value.len() > 2048 {
            return Err(Error::Address);
        }
        let url = Url::parse(value.trim()).map_err(|_| Error::Address)?;
        let loopback = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if !(url.scheme() == "https" || url.scheme() == "http" && loopback)
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || url.path() != "/"
        {
            return Err(Error::Address);
        }
        Ok(Self(url))
    }
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
    pub(crate) fn url(&self, path: &str) -> Url {
        self.0.join(path).expect("static root-relative path")
    }
    pub(crate) fn origin(&self) -> String {
        self.0.origin().ascii_serialization()
    }
    pub(crate) fn websocket(&self) -> Url {
        let mut url = self.url("/ws");
        url.set_scheme(if self.0.scheme() == "https" {
            "wss"
        } else {
            "ws"
        })
        .expect("known scheme");
        url
    }
    /// Invitations use the `/join` path so the Android app can claim exactly
    /// these links (App Links cannot match a fragment); the server serves the
    /// Web client there as well. Plain `/#room=…` links stay valid.
    pub(crate) fn invite_link(&self, room: Uuid, token: &str) -> String {
        let mut url = self.url(JOIN_PATH);
        let fragment = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("room", &room.to_string())
            .append_pair("invite", token)
            .finish();
        url.set_fragment(Some(&fragment));
        url.into()
    }
}
impl TryFrom<String> for Endpoint {
    type Error = Error;
    fn try_from(value: String) -> Result<Self, Error> {
        Self::parse(&value)
    }
}
impl From<Endpoint> for String {
    fn from(value: Endpoint) -> Self {
        value.0.into()
    }
}

pub struct Invitation {
    pub endpoint: Endpoint,
    pub room_id: Uuid,
    pub(crate) token: String,
}
impl Invitation {
    pub fn parse(value: &str) -> Result<Self, Error> {
        if value.len() > 16_384 {
            return Err(Error::Invitation);
        }
        let mut url = Url::parse(value.trim()).map_err(|_| Error::Invitation)?;
        let fragment = url.fragment().ok_or(Error::Invitation)?.to_owned();
        url.set_fragment(None);
        if url.path() == JOIN_PATH {
            url.set_path("/");
        }
        let endpoint = Endpoint::parse(url.as_str()).map_err(|_| Error::Invitation)?;
        let pairs: Vec<_> = url::form_urlencoded::parse(fragment.as_bytes()).collect();
        let single = |key| {
            let values: Vec<_> = pairs.iter().filter(|(k, _)| k == key).collect();
            (values.len() == 1)
                .then(|| values[0].1.as_ref())
                .ok_or(Error::Invitation)
        };
        let room_id = Uuid::parse_str(single("room")?).map_err(|_| Error::Invitation)?;
        let token = single("invite")?.to_owned();
        if token.is_empty() || token.len() > 4096 {
            return Err(Error::Invitation);
        }
        // Untrusted hint only: the coordinator verifies the signature. Reject
        // mismatched links before selecting an existing identity or allocating one.
        let payload = URL_SAFE_NO_PAD
            .decode(token.split('.').next().ok_or(Error::Invitation)?)
            .map_err(|_| Error::Invitation)?;
        let claims: serde_json::Value =
            serde_json::from_slice(&payload).map_err(|_| Error::Invitation)?;
        if claims.get("roomId").and_then(|v| v.as_str()) != Some(room_id.to_string().as_str()) {
            return Err(Error::Invitation);
        }
        Ok(Self {
            endpoint,
            room_id,
            token,
        })
    }
}
