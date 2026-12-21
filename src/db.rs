use rusqlite::{Connection, params};
use std::sync::{Arc, Mutex};

/// Wrapper around the SQLite database connection.
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn new(path: &str) -> Result<Self, rusqlite::Error> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "foreign_keys", &true)?;
        Ok(Database {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Create the tables if they don't exist.
    pub fn init_tables(&self) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS channels (
                t_channel_name TEXT PRIMARY KEY NOT NULL UNIQUE,
                ignore BOOLEAN
            );
            CREATE TABLE IF NOT EXISTS handles (
                t_channel_name TEXT REFERENCES channels (t_channel_name) NOT NULL,
                t_handle_name TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS modules (
                t_channel_name TEXT REFERENCES channels (t_channel_name) NOT NULL,
                t_module_name TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS openai_apikeys (
                t_nick TEXT PRIMARY KEY NOT NULL UNIQUE,
                t_key TEXT NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    /// Get all non-ignored channel names.
    pub fn get_channels(&self) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT t_channel_name FROM channels WHERE ignore != 1")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Get handles for a channel.
    pub fn get_handles(&self, channel: &str) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT t_handle_name FROM handles WHERE t_channel_name = ? COLLATE NOCASE",
        )?;
        let rows = stmt.query_map(params![channel], |row| row.get::<_, String>(0))?;
        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Check if a module is enabled in a channel.
    pub fn is_module_enabled(&self, channel: &str, module: &str) -> Result<bool, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT t_module_name FROM modules WHERE t_channel_name = ? COLLATE NOCASE",
        )?;
        let rows = stmt.query_map(params![channel], |row| row.get::<_, String>(0))?;
        for row in rows {
            let m = row?;
            if m.eq_ignore_ascii_case(module) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Get all enabled modules in a channel.
    pub fn get_modules(&self, channel: &str) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT t_module_name FROM modules WHERE t_channel_name = ? COLLATE NOCASE",
        )?;
        let rows = stmt.query_map(params![channel], |row| row.get::<_, String>(0))?;
        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }
    /// Enable a module in a channel.
    pub fn enable_module(&self, channel: &str, module: &str) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO channels (t_channel_name) VALUES (?)",
            params![channel],
        )?;
        let mut stmt = conn.prepare(
            "SELECT COUNT(*) FROM modules WHERE t_channel_name = ? AND t_module_name = ? COLLATE NOCASE",
        )?;
        let count: i64 = stmt.query_row(params![channel, module], |row| row.get(0))?;
        if count == 0 {
            conn.execute(
                "INSERT INTO modules (t_channel_name, t_module_name) VALUES (?, ?)",
                params![channel, module],
            )?;
        }
        Ok(())
    }

    /// Disable a module in a channel.
    pub fn disable_module(&self, channel: &str, module: &str) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM modules WHERE t_channel_name = ? AND t_module_name = ?",
            params![channel, module],
        )?;
        Ok(())
    }

    /// Set an OpenAI API key for a nick.
    pub fn set_openai_key(&self, nick: &str, key: &str) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO openai_apikeys (t_nick, t_key) VALUES (?, ?)",
            params![nick, key],
        )?;
        Ok(())
    }

    /// Get an OpenAI API key for a nick.
    pub fn get_openai_key(&self, nick: &str) -> Result<Option<String>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT t_key FROM openai_apikeys WHERE t_nick = ? COLLATE NOCASE",
        )?;
        let mut rows = stmt.query_map(params![nick], |row| row.get::<_, String>(0))?;
        if let Some(Ok(key)) = rows.next() {
            Ok(Some(key))
        } else {
            Ok(None)
        }
    }

    /// Delete an OpenAI API key for a nick.
    pub fn delete_openai_key(&self, nick: &str) -> Result<bool, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "DELETE FROM openai_apikeys WHERE t_nick = ? COLLATE NOCASE",
            params![nick],
        )?;
        Ok(changed > 0)
    }

    /// Add a handle (follow) for a channel.
    pub fn add_handle(&self, channel: &str, handle: &str) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO channels (t_channel_name) VALUES (?)",
            params![channel],
        )?;
        let mut stmt = conn.prepare(
            "SELECT COUNT(*) FROM handles WHERE t_channel_name = ? AND t_handle_name = ? COLLATE NOCASE",
        )?;
        let count: i64 = stmt.query_row(params![channel, handle], |row| row.get(0))?;
        if count == 0 {
            conn.execute(
                "INSERT INTO handles (t_channel_name, t_handle_name) VALUES (?, ?)",
                params![channel, handle],
            )?;
        }
        Ok(())
    }

    /// Remove a handle (unfollow) from a channel.
    pub fn remove_handle(&self, channel: &str, handle: &str) -> Result<bool, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "DELETE FROM handles WHERE t_channel_name = ? AND t_handle_name = ? COLLATE NOCASE",
            params![channel, handle],
        )?;
        Ok(changed > 0)
    }

    /// Check if a channel is ignored.
    pub fn is_channel_ignored(&self, channel: &str) -> Result<bool, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT ignore FROM channels WHERE t_channel_name = ? COLLATE NOCASE",
        )?;
        let mut rows = stmt.query_map(params![channel], |row| row.get::<_, i32>(0))?;
        if let Some(Ok(val)) = rows.next() {
            Ok(val == 1)
        } else {
            Ok(false)
        }
    }

    /// Set channel ignore status.
    pub fn set_channel_ignore(&self, channel: &str, ignore: bool) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO channels (t_channel_name, ignore) VALUES (?, ?)",
            params![channel, ignore as i32],
        )?;
        Ok(())
    }

    /// Get all ignored channels.
    pub fn get_ignored_channels(&self) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT t_channel_name FROM channels WHERE ignore = 1")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Record that the bot has joined a channel (inserts if not already present).
    pub fn join_channel(&self, channel: &str) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO channels (t_channel_name, ignore) VALUES (?, 0)",
            params![channel],
        )?;
        Ok(())
    }
}