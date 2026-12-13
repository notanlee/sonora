use crate::api::client::AppleMusicClient;
use crate::auth::jwt_extractor::TokenManager;
use crate::cache::db::CacheDb;
use crate::native::discord::DiscordRpcManager;
use crate::native::smtc::SmtcController;
use std::sync::RwLock;

pub struct AppState {
    pub http: reqwest::Client,
    pub tokens: TokenManager,
    pub api: AppleMusicClient,
    pub db: CacheDb,
    pub smtc: RwLock<Option<SmtcController>>,
    pub discord: DiscordRpcManager,
    pub proxy_port: RwLock<Option<u16>>,
}
