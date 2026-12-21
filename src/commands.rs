use crate::config::Config;
use crate::db::Database;
use crate::imdb;
use crate::urlread;
use crate::youtube;
use regex::Regex;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Debug, Clone)]
pub struct ChannelState {
    pub running: bool,
    pub openai_running: bool,
}

pub struct BotState {
    pub config: Config,
    pub db: Database,
    pub client: reqwest::Client,
    pub channels: Arc<Mutex<HashMap<String, ChannelState>>>,
}

const VALID_MODULES: &[&str] = &["url read", "imdb", "youtube read", "youtube search"];

pub async fn handle_message(
    state: &Arc<BotState>, nick: &str, ident: &str, hostname: &str,
    target: &str, message: &str,
    say: &dyn Fn(&str, &str), notice: &dyn Fn(&str, &str), join: &dyn Fn(&str),
) {
    if state.config.irc.ignore_hostnames.contains(&hostname.to_string())
        || state.config.irc.ignore_nicks.contains(&nick.to_string())
        || state.config.irc.ignore_idents.contains(&ident.to_string())
    { return; }

    if message == ".help" { send_help(nick, notice); return; }
    if message == ".bots" {
        notice(nick, &format!("{} [Rust], a multi-purpose bot for irc. Do .help for usage.", state.config.irc.nick));
        return;
    }
    if message == ".source" {
        notice(nick, &format!("{} [Rust] :: Source https://github.com/Underdoge/undertweet-rs", state.config.irc.nick));
        return;
    }
    if message == ".modules" { handle_modules(state, nick, target, hostname, notice); return; }
    if let Some(module) = extract_module_name(message, ".enable ") {
        handle_enable(state, nick, target, hostname, &module, notice); return;
    }
    if let Some(module) = extract_module_name(message, ".disable ") {
        handle_disable(state, nick, target, hostname, &module, notice); return;
    }
    if message.starts_with(".ignore ") { handle_ignore(state, hostname, message, notice); return; }
    if message.starts_with(".unignore ") { handle_unignore(state, hostname, message, notice); return; }
    if message == ".ignoring" { handle_ignoring(state, nick, hostname, notice); return; }
    if message.starts_with("join ") { handle_join_command(state, nick, hostname, message, notice, join); return; }

    if message.starts_with(".imdb ") {
        if is_module_enabled(state, target, "imdb") {
            imdb::handle_imdb_search(&state.config, &state.client, target, nick, message, &|to, msg| say(to, msg), &|from, msg| notice(from, msg)).await;
        } else { notice(nick, &format!("The 'imdb' module is not enabled in {}.", target)); }
        return;
    }
    if message.starts_with(".yt ") {
        if is_module_enabled(state, target, "youtube search") {
            let query = message.strip_prefix(".yt ").unwrap_or("").trim().to_string();
            youtube::handle_youtube_search(&state.config, &state.client, target, nick, &query, &|to, msg| say(to, msg), &|from, msg| notice(from, msg)).await;
        } else { notice(nick, &format!("The 'youtube search' module is not enabled in {}.", target)); }
        return;
    }

    let yt_re = Regex::new(r"(https?://)?(www\.)?(youtube\.com|youtu\.be)/.+").unwrap();
    if yt_re.is_match(message) {
        if is_module_enabled(state, target, "youtube read") {
            youtube::handle_youtube_link(&state.config, &state.client, target, message, &|to, msg| say(to, msg)).await;
        }
        return;
    }

    if urlread::contains_url(message) {
        if is_module_enabled(state, target, "url read") {
            urlread::handle_url_read(&state.client, target, message, &|to, msg| say(to, msg)).await;
        }
    }
}

fn is_module_enabled(state: &BotState, channel: &str, module: &str) -> bool {
    state.db.is_module_enabled(channel, module).unwrap_or(false)
}

fn send_help(nick: &str, notice: &dyn Fn(&str, &str)) {
    notice(nick, "Usage:");
    notice(nick, ".enable <module> - enables module in channel - must be OWNER (~) or bot admin.");
    notice(nick, ".disable <module> - disable module in channel - must be OWNER (~) or bot admin.");
    notice(nick, ".modules - get enabled modules in channel - must be OWNER (~) or bot admin.");
    notice(nick, "Available modules (case sensitive): 'url read', 'imdb', 'youtube read', 'youtube search'.");
    notice(nick, ".yt <query> - search YouTube");
    notice(nick, ".imdb <title> - search IMDb");
    notice(nick, ".help - this help message.");
}

fn extract_module_name(message: &str, prefix: &str) -> Option<String> {
    if let Some(rest) = message.strip_prefix(prefix) {
        let module = rest.trim().to_string();
        if VALID_MODULES.contains(&module.as_str()) { return Some(module); }
    }
    None
}

fn handle_modules(state: &Arc<BotState>, nick: &str, channel: &str, _hostname: &str, notice: &dyn Fn(&str, &str)) {
    match state.db.get_modules(channel) {
        Ok(modules) if !modules.is_empty() => {
            notice(nick, &format!("Enabled modules in {}: {}.", channel, modules.join(", ")));
        }
        _ => { notice(nick, &format!("No modules enabled in {}.", channel)); }
    }
}

fn handle_enable(state: &Arc<BotState>, nick: &str, channel: &str, _hostname: &str, module: &str, notice: &dyn Fn(&str, &str)) {
    match state.db.enable_module(channel, module) {
        Ok(_) => notice(nick, &format!("Enabled '{}' module in {}.", module, channel)),
        Err(e) => notice(nick, &format!("Error: {}", e)),
    }
}

fn handle_disable(state: &Arc<BotState>, nick: &str, channel: &str, _hostname: &str, module: &str, notice: &dyn Fn(&str, &str)) {
    match state.db.disable_module(channel, module) {
        Ok(_) => notice(nick, &format!("Disabled '{}' module in {}.", module, channel)),
        Err(e) => notice(nick, &format!("Error: {}", e)),
    }
}

fn handle_ignore(state: &Arc<BotState>, hostname: &str, message: &str, notice: &dyn Fn(&str, &str)) {
    if !state.config.irc.admin_hostnames.contains(&hostname.to_string()) {
        notice("", "You must be bot admin to perform that action."); return;
    }
    let re = Regex::new(r"#.+").unwrap();
    if let Some(caps) = re.captures(message) {
        if let Some(channel) = caps.get(0) {
            let _ = state.db.set_channel_ignore(channel.as_str(), true);
            notice("", &format!("Now ignoring '{}' channel.", channel.as_str()));
        }
    }
}

fn handle_unignore(state: &Arc<BotState>, hostname: &str, message: &str, notice: &dyn Fn(&str, &str)) {
    if !state.config.irc.admin_hostnames.contains(&hostname.to_string()) {
        notice("", "You must be bot admin to perform that action."); return;
    }
    let re = Regex::new(r"#.+").unwrap();
    if let Some(caps) = re.captures(message) {
        if let Some(channel) = caps.get(0) {
            let _ = state.db.set_channel_ignore(channel.as_str(), false);
            notice("", &format!("Removed '{}' channel ignore.", channel.as_str()));
        }
    }
}

fn handle_ignoring(state: &Arc<BotState>, nick: &str, hostname: &str, notice: &dyn Fn(&str, &str)) {
    if !state.config.irc.admin_hostnames.contains(&hostname.to_string()) {
        notice(nick, "You must be bot admin to perform that action."); return;
    }
    match state.db.get_ignored_channels() {
        Ok(channels) if !channels.is_empty() => {
            notice(nick, &format!("Ignored channels: {}.", channels.join(", ")));
        }
        _ => { notice(nick, "No ignored channels."); }
    }
}

fn handle_join_command(
    state: &Arc<BotState>, nick: &str, hostname: &str, message: &str,
    notice: &dyn Fn(&str, &str), join: &dyn Fn(&str),
) {
    // Check if the sender is an admin (by nick or hostname)
    let is_admin_nick = state.config.irc.admin_nicks.contains(&nick.to_string());
    let is_admin_hostname = state.config.irc.admin_hostnames.contains(&hostname.to_string());
    if !is_admin_nick && !is_admin_hostname {
        notice(nick, "You must be a bot admin to perform that action.");
        return;
    }

    let channel = message.strip_prefix("join ").unwrap_or("").trim().to_string();
    if channel.is_empty() {
        notice(nick, "Usage: join <#channel_name>");
        return;
    }

    // Check if the channel is ignored in the database
    if state.db.is_channel_ignored(&channel).unwrap_or(false) {
        notice(nick, &format!("Channel '{}' is server-side ignored.", channel));
        return;
    }

    println!("Admin {}!{} requested join to {}", nick, hostname, channel);
    join(&channel);
    let _ = state.db.join_channel(&channel);
    notice(nick, &format!("Joined {}.", channel));
}
