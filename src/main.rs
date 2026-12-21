mod colors;
mod commands;
mod config;
mod db;
mod imdb;
mod urlread;
mod youtube;

use commands::BotState;
use db::Database;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use futures::prelude::*;
use irc::client::prelude::*;
use irc::proto::Response;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config_path = std::env::var("CONFIG_PATH").unwrap_or_else(|_| "config.json".to_string());
    let app_config = config::Config::load(&config_path)?;
    println!("Loaded config from {}", config_path);

    let db_path = &app_config.sqlite3.filename;
    let database = Database::new(db_path)?;
    database.init_tables()?;
    println!("Database initialized at {}", db_path);

    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36")
        .build()?;

    let state = Arc::new(BotState {
        config: app_config.clone(),
        db: database,
        client,
        channels: Arc::new(Mutex::new(HashMap::new())),
    });

    let nick = app_config.irc.nick.clone();
    let server = app_config.irc.host.clone();
    let port = app_config.irc.port;
    let password = app_config.irc.pass.clone();
    let tls = app_config.irc.tls;

    println!("Connecting to IRC {}:{} (TLS: {})", server, port, tls);

    let irc_config = irc::client::data::Config {
        nickname: Some(nick.clone()),
        username: Some(nick.clone()),
        realname: Some(nick.clone()),
        server: Some(server.clone()),
        port: Some(port),
        use_tls: Some(tls),
        nick_password: Some(password),
        channels: vec![], // Don't auto-join from config; we handle it after MOTD
        ping_time: Some(120),
        ping_timeout: Some(60),
        ..irc::client::data::Config::default()
    };

    let mut irc_client = Client::from_config(irc_config).await?;

    // Send NICK/USER to register with the IRC server.
    // The irc crate's built-in handler will auto-join channels from the config
    // once the MOTD is received (RPL_ENDOFMOTD / ERR_NOMOTD).
    irc_client.identify()?;

    println!("Registered as {}, waiting for MOTD to join channels...", nick);

    let state_loop = Arc::clone(&state);
    let mut stream = irc_client.stream()?;
    let mut motd_received = false;

    while let Some(message) = stream.next().await {
        match message {
            Ok(msg) => {
                // Detect MOTD end to trigger channel joining
                if !motd_received {
                    match &msg.command {
                        Command::Response(Response::RPL_ENDOFMOTD, _)
                        | Command::Response(Response::ERR_NOMOTD, _) => {
                            motd_received = true;
                            println!("MOTD received, joining channels...");

                            // Determine which channels to join:
                            // 1. Non-ignored channels from the database
                            // 2. Config file channels (if DB has none)
                            // 3. "#testing" (if neither has any)
                            let db_channels = state_loop.db.get_channels().unwrap_or_default();
                            let config_channels = state_loop.config.irc.channels.clone();
                            let used_fallback = db_channels.is_empty() && config_channels.is_empty();

                            let channels_to_join: Vec<String> = if !db_channels.is_empty() {
                                println!("Joining {} channel(s) from database", db_channels.len());
                                db_channels
                            } else if !config_channels.is_empty() {
                                println!("Joining {} channel(s) from config", config_channels.len());
                                config_channels
                            } else {
                                println!("No channels in DB or config, joining #testing");
                                vec!["#testing".to_string()]
                            };

                            for chan in &channels_to_join {
                                let _ = irc_client.send_join(chan);
                            }

                            // If we fell back to #testing, send a message
                            if used_fallback {
                                let _ = irc_client.send_privmsg("#testing", "No channels to join, joined #testing in the meantime...");
                            }
                        }
                        _ => {}
                    }
                }

                match &msg.command {
                    Command::JOIN(chan, _, _) => {
                        let source_nick = match &msg.prefix {
                            Some(irc::proto::Prefix::Nickname(n, _, _)) => n.clone(),
                            _ => String::new(),
                        };
                        if source_nick == nick {
                            println!("Joined channel: {}", chan);
                            let _ = state_loop.db.join_channel(&chan);
                        }
                    }
                    Command::INVITE(invited_nick, channel) => {
                        let prefix_str = match &msg.prefix {
                            Some(irc::proto::Prefix::Nickname(n, user, host)) => {
                                format!("{}!{}@{}", n, user, host)
                            }
                            Some(irc::proto::Prefix::ServerName(name)) => name.clone(),
                            None => String::new(),
                        };
                        let inviter_nick = extract_nick(&prefix_str);
                        let inviter_hostname = extract_hostname(&prefix_str);
                        let inviter_ident = extract_ident(&prefix_str);

                        println!("Invite received: {} invited by {}!{}@{} to {}", invited_nick, inviter_nick, inviter_ident, inviter_hostname, channel);

                        // Check if the channel is server-side ignored in the database
                        let is_ignored = state_loop.db.is_channel_ignored(channel).unwrap_or(false);

                        // Check if the inviter is in the ignore list
                        let inviter_ignored = state_loop.config.irc.ignore_hostnames.contains(&inviter_hostname)
                            || state_loop.config.irc.ignore_nicks.contains(&inviter_nick)
                            || state_loop.config.irc.ignore_idents.contains(&inviter_ident);

                        if !is_ignored && !inviter_ignored {
                            println!("Joining channel {} (invited by {})", channel, inviter_nick);
                            let _ = irc_client.send_join(&channel);
                        } else {
                            println!("Ignoring invite to {} from {} (ignored: {}, inviter ignored: {})", channel, inviter_nick, is_ignored, inviter_ignored);
                            let _ = irc_client.send_notice(&inviter_nick, &format!("Channel '{}' is server side ignored.", channel));
                        }
                    }
                    Command::PRIVMSG(target, text) => {
                        let prefix_str = match &msg.prefix {
                            Some(irc::proto::Prefix::Nickname(nick, user, host)) => {
                                format!("{}!{}@{}", nick, user, host)
                            }
                            Some(irc::proto::Prefix::ServerName(name)) => name.clone(),
                            None => String::new(),
                        };
                        let nick = extract_nick(&prefix_str);
                        let hostname = extract_hostname(&prefix_str);
                        let ident = extract_ident(&prefix_str);
                        let target_str = target.to_string();
                        let text_str = text.to_string();

                        commands::handle_message(
                            &state_loop, &nick, &ident, &hostname, &target_str, &text_str,
                            &|to, msg| { let _ = irc_client.send_privmsg(to, msg); },
                            &|from, msg| { let _ = irc_client.send_notice(from, msg); },
                            &|chan| { let _ = irc_client.send_join(chan); },
                        ).await;
                    }
                    _ => {}
                }
            }
            Err(e) => {
                eprintln!("IRC stream error: {}", e);
                tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
            }
        }
    }

    println!("Shutting down...");
    Ok(())
}

fn extract_nick(source: &str) -> String {
    source.split('!').next().unwrap_or(source).to_string()
}

fn extract_ident(source: &str) -> String {
    source.split('!').nth(1).and_then(|s| s.split('@').next()).unwrap_or("").to_string()
}

fn extract_hostname(source: &str) -> String {
    source.split('@').nth(1).unwrap_or("").to_string()
}
