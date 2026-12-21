use serde::Deserialize;
use std::fs;

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub irc: IrcConfig,
    pub sqlite3: Sqlite3Config,
    pub youtube: YoutubeConfig,
    pub twitter: TwitterConfig,
    pub omdb: OmdbConfig,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct IrcConfig {
    pub nick: String,
    pub host: String,
    pub port: u16,
    pub pass: String,
    pub tls: bool,
    pub channels: Vec<String>,
    pub admin_hostnames: Vec<String>,
    pub admin_nicks: Vec<String>,
    pub ignore_hostnames: Vec<String>,
    pub ignore_nicks: Vec<String>,
    pub ignore_channels: Vec<String>,
    pub ignore_idents: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Sqlite3Config {
    pub filename: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct YoutubeConfig {
    pub api_key: String,
    pub videos_url: String,
    pub search_url: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct TwitterConfig {
    pub bearer_token: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OmdbConfig {
    pub api_key: String,
}


impl Config {
    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = fs::read_to_string(path)?;
        let config: Config = serde_json::from_str(&content)?;
        Ok(config)
    }
}