use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct MemoryEntry {
    pub user_id: u64,
    pub guild_id: u64,
    pub summary: String,
}

#[derive(Debug, Default)]
pub struct MemoryStore {
    entries: HashMap<(u64, u64), MemoryEntry>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn upsert(&mut self, user_id: u64, guild_id: u64, summary: impl Into<String>) {
        self.entries.insert(
            (user_id, guild_id),
            MemoryEntry {
                user_id,
                guild_id,
                summary: summary.into(),
            },
        );
    }

    pub fn get(&self, user_id: u64, guild_id: u64) -> Option<&MemoryEntry> {
        self.entries.get(&(user_id, guild_id))
    }

    pub fn clear_user(&mut self, user_id: u64) {
        self.entries
            .retain(|(entry_user, _), _| *entry_user != user_id);
    }
}
