/// Immutable content metadata published to a club.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContentManifest {
    pub id: String,
    pub version: i64,
    pub title: String,
    pub object_key: String,
    pub sha256: String,
    pub size_bytes: i64,
    pub license: String,
}
