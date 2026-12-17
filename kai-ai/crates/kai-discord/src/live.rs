//! Các lệnh cần gọi trực tiếp Discord API: thông tin server/người dùng, ticket, nuke
//! và `DiscordNotifier` để scheduler gửi nhắc nhở/giveaway thật.

use anyhow::{anyhow, bail, Result};
use kai_scheduler::{sanitize_user_text, Notifier};
use serenity::all::{
    Channel, ChannelId, ChannelType, CreateAllowedMentions, CreateChannel, CreateEmbed,
    CreateEmbedFooter, CreateMessage, EmojiId, GuildId, PermissionOverwrite,
    PermissionOverwriteType, Permissions, RoleId, UserId,
};
use serenity::async_trait;
use serenity::http::Http;
use sqlx::SqlitePool;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

const NUKE_CONFIRM_WINDOW: Duration = Duration::from_secs(60);
const NUKE_MAX_PENDING: usize = 1_000;
const MAX_OPEN_TICKETS_PER_USER: i64 = 3;
const EMBED_COLOR: u32 = 0x5865F2;

fn db_id(id: u64) -> Result<i64> {
    i64::try_from(id).map_err(|_| anyhow!("ID nằm ngoài phạm vi hỗ trợ."))
}

fn truncate(input: &str, max_chars: usize) -> String {
    input.chars().take(max_chars).collect()
}

// ───────────────────────── Notifier cho scheduler ─────────────────────────

pub struct DiscordNotifier {
    http: Arc<Http>,
}

impl DiscordNotifier {
    pub fn new(token: &str) -> Self {
        Self {
            http: Arc::new(Http::new(token)),
        }
    }
}

#[async_trait]
impl Notifier for DiscordNotifier {
    async fn send_channel(
        &self,
        channel_id: i64,
        content: &str,
        mention_users: &[i64],
    ) -> Result<()> {
        let channel = ChannelId::new(u64::try_from(channel_id)?);
        let users: Vec<UserId> = mention_users
            .iter()
            .filter_map(|id| u64::try_from(*id).ok())
            .filter(|id| *id != 0)
            .map(UserId::new)
            .collect();
        let message = CreateMessage::new()
            .content(truncate(content, 1_990))
            .allowed_mentions(CreateAllowedMentions::new().users(users));
        channel.send_message(&*self.http, message).await?;
        Ok(())
    }

    async fn send_dm(&self, user_id: i64, content: &str) -> Result<()> {
        let user = UserId::new(u64::try_from(user_id)?);
        let dm = user.create_dm_channel(&*self.http).await?;
        let message = CreateMessage::new()
            .content(truncate(content, 1_990))
            .allowed_mentions(CreateAllowedMentions::new());
        dm.id.send_message(&*self.http, message).await?;
        Ok(())
    }
}

// ───────────────────────── Phân tích tham số ─────────────────────────

/// Lấy snowflake từ `<@id>`, `<@!id>`, `<@&id>`, `<#id>` hoặc số trần.
pub fn parse_snowflake(token: &str) -> Option<u64> {
    let t = token.trim();
    let t = t.strip_prefix("<").unwrap_or(t);
    let t = t.strip_suffix('>').unwrap_or(t);
    let t = t.trim_start_matches(['@', '!', '&', '#']);
    let id = t.parse::<u64>().ok()?;
    (id != 0).then_some(id)
}

/// `<:name:id>` hoặc `<a:name:id>` → (tên, id, animated).
pub fn parse_custom_emoji(token: &str) -> Option<(String, u64, bool)> {
    let inner = token.trim().strip_prefix('<')?.strip_suffix('>')?;
    let animated = inner.starts_with("a:");
    let inner = inner
        .strip_prefix("a:")
        .or_else(|| inner.strip_prefix(':'))?;
    let (name, id) = inner.rsplit_once(':')?;
    let id = id.parse::<u64>().ok()?;
    (!name.is_empty() && id != 0).then(|| (name.to_string(), id, animated))
}

// ───────────────────────── Thông tin ─────────────────────────

pub struct LiveReply {
    pub content: Option<String>,
    pub embed: Option<CreateEmbed>,
}

impl LiveReply {
    fn text(content: impl Into<String>) -> Self {
        Self {
            content: Some(content.into()),
            embed: None,
        }
    }
    fn embed(embed: CreateEmbed) -> Self {
        Self {
            content: None,
            embed: Some(embed),
        }
    }
}

pub fn is_live_utility(command: &str) -> bool {
    matches!(
        command,
        "serverinfo" | "userinfo" | "avatar" | "roleinfo" | "channelinfo" | "perms" | "emojiinfo"
    )
}

fn ts(unix: i64) -> String {
    format!("<t:{unix}:F> (<t:{unix}:R>)")
}

fn target_user(mentioned: &[UserId], payload: &str, author: UserId) -> UserId {
    mentioned
        .first()
        .copied()
        .or_else(|| {
            payload
                .split_whitespace()
                .next()
                .and_then(parse_snowflake)
                .map(UserId::new)
        })
        .unwrap_or(author)
}

pub async fn run_live_utility(
    http: &Http,
    guild_id: Option<GuildId>,
    channel_id: ChannelId,
    author: UserId,
    mentioned: &[UserId],
    command: &str,
    payload: &str,
) -> LiveReply {
    match build_live_reply(
        http, guild_id, channel_id, author, mentioned, command, payload,
    )
    .await
    {
        Ok(reply) => reply,
        Err(error) => {
            tracing::warn!(%error, command, "live utility failed");
            LiveReply::text(format!("❌ {}", crate::public_error(&error)))
        }
    }
}

async fn build_live_reply(
    http: &Http,
    guild_id: Option<GuildId>,
    channel_id: ChannelId,
    author: UserId,
    mentioned: &[UserId],
    command: &str,
    payload: &str,
) -> Result<LiveReply> {
    match command {
        "serverinfo" => {
            let guild_id =
                guild_id.ok_or_else(|| anyhow!("Lệnh này chỉ dùng được trong server."))?;
            let guild = guild_id.to_partial_guild_with_counts(http).await?;
            let channels = guild_id.channels(http).await?;
            let text = channels
                .values()
                .filter(|c| c.kind == ChannelType::Text)
                .count();
            let voice = channels
                .values()
                .filter(|c| matches!(c.kind, ChannelType::Voice | ChannelType::Stage))
                .count();
            let categories = channels
                .values()
                .filter(|c| c.kind == ChannelType::Category)
                .count();
            let mut embed = CreateEmbed::new()
                .title(format!("🖥️ {}", guild.name))
                .colour(EMBED_COLOR)
                .field("ID", format!("`{}`", guild.id), true)
                .field("Chủ server", format!("<@{}>", guild.owner_id), true)
                .field(
                    "Thành viên",
                    guild.approximate_member_count.unwrap_or(0).to_string(),
                    true,
                )
                .field(
                    "Kênh",
                    format!("💬 {text} · 🔊 {voice} · 📁 {categories}"),
                    false,
                )
                .field("Vai trò", guild.roles.len().to_string(), true)
                .field("Emoji", guild.emojis.len().to_string(), true)
                .field(
                    "Boost",
                    guild.premium_subscription_count.unwrap_or(0).to_string(),
                    true,
                )
                .field("Tạo lúc", ts(guild.id.created_at().unix_timestamp()), false);
            if let Some(icon) = guild.icon_url() {
                embed = embed.thumbnail(icon);
            }
            Ok(LiveReply::embed(embed))
        }
        "userinfo" | "avatar" => {
            let uid = target_user(mentioned, payload, author);
            let user = http.get_user(uid).await?;
            if command == "avatar" {
                let url = user.face();
                return Ok(LiveReply::embed(
                    CreateEmbed::new()
                        .title(format!("🖼️ Avatar của {}", user.name))
                        .url(url.clone())
                        .image(url)
                        .colour(EMBED_COLOR),
                ));
            }
            let mut embed = CreateEmbed::new()
                .title(format!("👤 {}", user.name))
                .thumbnail(user.face())
                .colour(EMBED_COLOR)
                .field("ID", format!("`{}`", user.id), true)
                .field("Bot", if user.bot { "Có" } else { "Không" }, true)
                .field(
                    "Tạo tài khoản",
                    ts(user.id.created_at().unix_timestamp()),
                    false,
                );
            if let Some(guild_id) = guild_id {
                if let Ok(member) = guild_id.member(http, uid).await {
                    if let Some(joined) = member.joined_at {
                        embed = embed.field("Vào server", ts(joined.unix_timestamp()), false);
                    }
                    if let Some(nick) = &member.nick {
                        embed = embed.field("Biệt danh", sanitize_user_text(nick, 64), true);
                    }
                    embed = embed.field("Số vai trò", member.roles.len().to_string(), true);
                }
            }
            Ok(LiveReply::embed(embed))
        }
        "roleinfo" => {
            let guild_id =
                guild_id.ok_or_else(|| anyhow!("Lệnh này chỉ dùng được trong server."))?;
            let query = payload.trim();
            if query.is_empty() {
                bail!("Dùng `roleinfo <@vai trò|id|tên>`.");
            }
            let guild = guild_id.to_partial_guild(http).await?;
            let wanted = parse_snowflake(query).map(RoleId::new);
            let role = guild
                .roles
                .values()
                .find(|r| Some(r.id) == wanted || r.name.eq_ignore_ascii_case(query))
                .ok_or_else(|| anyhow!("Không tìm thấy vai trò đó."))?;
            let embed = CreateEmbed::new()
                .title(format!("🎭 {}", sanitize_user_text(&role.name, 100)))
                .colour(if role.colour.0 == 0 {
                    EMBED_COLOR
                } else {
                    role.colour.0
                })
                .field("ID", format!("`{}`", role.id), true)
                .field("Màu", role.colour.hex(), true)
                .field("Vị trí", role.position.to_string(), true)
                .field("Tách nhóm", if role.hoist { "Có" } else { "Không" }, true)
                .field(
                    "Cho phép mention",
                    if role.mentionable { "Có" } else { "Không" },
                    true,
                )
                .field(
                    "Quản trị viên",
                    if role.permissions.administrator() {
                        "Có"
                    } else {
                        "Không"
                    },
                    true,
                )
                .field("Tạo lúc", ts(role.id.created_at().unix_timestamp()), false);
            Ok(LiveReply::embed(embed))
        }
        "channelinfo" => {
            let target = payload
                .split_whitespace()
                .next()
                .and_then(parse_snowflake)
                .map(ChannelId::new)
                .unwrap_or(channel_id);
            match target.to_channel(http).await? {
                Channel::Guild(channel) => {
                    let mut embed = CreateEmbed::new()
                        .title(format!("#️⃣ {}", sanitize_user_text(&channel.name, 100)))
                        .colour(EMBED_COLOR)
                        .field("ID", format!("`{}`", channel.id), true)
                        .field("Loại", format!("{:?}", channel.kind), true)
                        .field("NSFW", if channel.nsfw { "Có" } else { "Không" }, true)
                        .field(
                            "Slowmode",
                            format!("{}s", channel.rate_limit_per_user.unwrap_or(0)),
                            true,
                        )
                        .field(
                            "Tạo lúc",
                            ts(channel.id.created_at().unix_timestamp()),
                            false,
                        );
                    if let Some(topic) = channel.topic.as_deref().filter(|t| !t.is_empty()) {
                        embed = embed.field("Chủ đề", sanitize_user_text(topic, 500), false);
                    }
                    if let Some(parent) = channel.parent_id {
                        embed = embed.field("Danh mục", format!("<#{parent}>"), true);
                    }
                    Ok(LiveReply::embed(embed))
                }
                _ => bail!("Đây không phải kênh trong server."),
            }
        }
        "perms" => {
            let guild_id =
                guild_id.ok_or_else(|| anyhow!("Lệnh này chỉ dùng được trong server."))?;
            let uid = target_user(mentioned, payload, author);
            let guild = guild_id.to_partial_guild(http).await?;
            let member = guild_id.member(http, uid).await?;
            let channel = match channel_id.to_channel(http).await? {
                Channel::Guild(c) => c,
                _ => bail!("Đây không phải kênh trong server."),
            };
            let permissions = guild.user_permissions_in(&channel, &member);
            let names = permissions.get_permission_names();
            let list = if permissions.contains(Permissions::ADMINISTRATOR) {
                "Quản trị viên (toàn quyền)".to_string()
            } else if names.is_empty() {
                "Không có quyền nào".to_string()
            } else {
                names.join(", ")
            };
            Ok(LiveReply::embed(
                CreateEmbed::new()
                    .title("🔐 Quyền trong kênh này")
                    .description(truncate(&list, 3_800))
                    .footer(CreateEmbedFooter::new(format!("Người dùng {uid}")))
                    .colour(EMBED_COLOR),
            ))
        }
        "emojiinfo" => {
            let token = payload.split_whitespace().next().unwrap_or("");
            let (name, id, animated) = parse_custom_emoji(token)
                .ok_or_else(|| anyhow!("Dùng `emojiinfo <emoji tùy chỉnh của server>`."))?;
            let ext = if animated { "gif" } else { "png" };
            let url = format!("https://cdn.discordapp.com/emojis/{id}.{ext}");
            Ok(LiveReply::embed(
                CreateEmbed::new()
                    .title(format!("😀 {}", sanitize_user_text(&name, 64)))
                    .thumbnail(url.clone())
                    .url(url)
                    .colour(EMBED_COLOR)
                    .field("ID", format!("`{id}`"), true)
                    .field("Động", if animated { "Có" } else { "Không" }, true)
                    .field(
                        "Tạo lúc",
                        ts(EmojiId::new(id).created_at().unix_timestamp()),
                        false,
                    ),
            ))
        }
        _ => bail!("Lệnh không được hỗ trợ."),
    }
}

// ───────────────────────── Ticket ─────────────────────────

pub async fn open_ticket(
    http: &Http,
    pool: &SqlitePool,
    guild_id: GuildId,
    author: UserId,
    topic: &str,
) -> Result<String> {
    let guild = db_id(guild_id.get())?;
    let owner = db_id(author.get())?;
    let open: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM tickets WHERE guild_id=? AND owner_id=? AND status='open'",
    )
    .bind(guild)
    .bind(owner)
    .fetch_one(pool)
    .await?;
    if open >= MAX_OPEN_TICKETS_PER_USER {
        bail!("Bạn đang có {open} ticket mở (tối đa {MAX_OPEN_TICKETS_PER_USER}). Hãy đóng bớt bằng `ticketclose`.");
    }
    let topic = {
        let cleaned = sanitize_user_text(topic.trim(), 100);
        if cleaned.is_empty() {
            "Hỗ trợ".to_string()
        } else {
            cleaned
        }
    };
    let now = chrono::Utc::now().timestamp();
    let ticket_id = sqlx::query(
        "INSERT INTO tickets(guild_id, channel_id, owner_id, topic, created_at) VALUES(?, 0, ?, ?, ?)",
    )
    .bind(guild)
    .bind(owner)
    .bind(&topic)
    .bind(now)
    .execute(pool)
    .await?
    .last_insert_rowid();

    let bot = http.get_current_user().await?.id;
    let view =
        Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES | Permissions::READ_MESSAGE_HISTORY;
    let overwrites = vec![
        PermissionOverwrite {
            allow: Permissions::empty(),
            deny: Permissions::VIEW_CHANNEL,
            kind: PermissionOverwriteType::Role(RoleId::new(guild_id.get())),
        },
        PermissionOverwrite {
            allow: view,
            deny: Permissions::empty(),
            kind: PermissionOverwriteType::Member(author),
        },
        PermissionOverwrite {
            allow: view | Permissions::MANAGE_CHANNELS,
            deny: Permissions::empty(),
            kind: PermissionOverwriteType::Member(bot),
        },
    ];
    let created = guild_id
        .create_channel(
            http,
            CreateChannel::new(format!("ticket-{ticket_id:04}"))
                .kind(ChannelType::Text)
                .topic(topic.clone())
                .permissions(overwrites),
        )
        .await;
    let channel = match created {
        Ok(channel) => channel,
        Err(error) => {
            let _ = sqlx::query("DELETE FROM tickets WHERE id=?")
                .bind(ticket_id)
                .execute(pool)
                .await;
            return Err(error.into());
        }
    };
    sqlx::query("UPDATE tickets SET channel_id=? WHERE id=?")
        .bind(db_id(channel.id.get())?)
        .bind(ticket_id)
        .execute(pool)
        .await?;
    let welcome = CreateMessage::new()
        .content(format!(
            "🎫 Xin chào <@{}>! Ticket **#{ticket_id}** — chủ đề: **{topic}**.\nHãy mô tả vấn đề, quản trị viên sẽ hỗ trợ sớm. Dùng `ticketclose` để đóng.",
            author.get()
        ))
        .allowed_mentions(CreateAllowedMentions::new().users([author]));
    let _ = channel.id.send_message(http, welcome).await;
    Ok(format!(
        "🎫 Ticket **#{ticket_id}** đã được tạo: <#{}>",
        channel.id.get()
    ))
}

pub async fn close_ticket(
    http: &Http,
    pool: &SqlitePool,
    guild_id: GuildId,
    channel_id: ChannelId,
    author: UserId,
    is_admin: bool,
) -> Result<String> {
    let row: Option<(i64, i64, String)> = sqlx::query_as(
        "SELECT id, owner_id, status FROM tickets WHERE channel_id=? AND guild_id=?",
    )
    .bind(db_id(channel_id.get())?)
    .bind(db_id(guild_id.get())?)
    .fetch_optional(pool)
    .await?;
    let Some((ticket_id, owner, status)) = row else {
        bail!("Kênh này không phải là ticket.");
    };
    if status != "open" {
        bail!("Ticket này đã được đóng.");
    }
    if owner != db_id(author.get())? && !is_admin {
        bail!("Chỉ chủ ticket hoặc quản trị viên mới được đóng ticket.");
    }
    sqlx::query("UPDATE tickets SET status='closed' WHERE id=?")
        .bind(ticket_id)
        .execute(pool)
        .await?;
    channel_id.delete(http).await?;
    Ok(String::new())
}

// ───────────────────────── Nuke ─────────────────────────

type NukeKey = (u64, u64);

fn nuke_pending() -> &'static Mutex<HashMap<NukeKey, (u64, Instant)>> {
    static PENDING: OnceLock<Mutex<HashMap<NukeKey, (u64, Instant)>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Trả về `Armed` ở lần gọi đầu, `Confirmed` khi cùng người xác nhận trong 60 giây.
#[derive(Debug, PartialEq, Eq)]
pub enum NukeStep {
    Armed,
    Confirmed,
}

pub fn nuke_step(
    pending: &Mutex<HashMap<NukeKey, (u64, Instant)>>,
    key: NukeKey,
    user: u64,
    confirming: bool,
    now: Instant,
) -> NukeStep {
    let mut map = pending
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map.retain(|_, (_, at)| now.saturating_duration_since(*at) < NUKE_CONFIRM_WINDOW);
    if confirming {
        if let Some((owner, _)) = map.get(&key) {
            if *owner == user {
                map.remove(&key);
                return NukeStep::Confirmed;
            }
        }
    }
    if map.len() >= NUKE_MAX_PENDING {
        map.clear();
    }
    map.insert(key, (user, now));
    NukeStep::Armed
}

/// Trả về chuỗi rỗng khi đã nuke xong (kênh cũ đã bị xóa nên không thể trả lời ở đó).
pub async fn run_nuke(
    http: &Http,
    guild_id: GuildId,
    channel_id: ChannelId,
    author: UserId,
    payload: &str,
) -> String {
    let confirming = matches!(
        payload.trim().to_lowercase().as_str(),
        "xacnhan" | "xác nhận" | "confirm"
    );
    let step = nuke_step(
        nuke_pending(),
        (guild_id.get(), channel_id.get()),
        author.get(),
        confirming,
        Instant::now(),
    );
    if step == NukeStep::Armed {
        return "☢️ **Nuke sẽ xóa kênh này và tạo lại kênh trống cùng cấu hình (mất toàn bộ tin nhắn).**\nGõ `!nuke xacnhan` trong 60 giây để xác nhận.".to_string();
    }
    match nuke_channel(http, guild_id, channel_id, author).await {
        Ok(()) => String::new(),
        Err(error) => {
            tracing::warn!(%error, "nuke failed");
            format!("❌ Không thể nuke kênh: {}", crate::public_error(&error))
        }
    }
}

async fn nuke_channel(
    http: &Http,
    guild_id: GuildId,
    channel_id: ChannelId,
    author: UserId,
) -> Result<()> {
    let channel = match channel_id.to_channel(http).await? {
        Channel::Guild(channel) => channel,
        _ => bail!("Đây không phải kênh trong server."),
    };
    if !matches!(channel.kind, ChannelType::Text | ChannelType::News) {
        bail!("Chỉ nuke được kênh văn bản.");
    }
    let mut builder = CreateChannel::new(channel.name.clone())
        .kind(channel.kind)
        .nsfw(channel.nsfw)
        .permissions(channel.permission_overwrites.clone())
        .position(channel.position)
        .rate_limit_per_user(channel.rate_limit_per_user.unwrap_or(0));
    if let Some(topic) = channel.topic.as_deref().filter(|t| !t.is_empty()) {
        builder = builder.topic(topic);
    }
    if let Some(parent) = channel.parent_id {
        builder = builder.category(parent);
    }
    // Tạo kênh mới trước, thành công rồi mới xóa kênh cũ: lỗi giữa chừng không làm mất kênh.
    let fresh = guild_id.create_channel(http, builder).await?;
    if let Err(error) = channel_id.delete(http).await {
        let _ = fresh.id.delete(http).await;
        return Err(error.into());
    }
    let _ = fresh
        .id
        .send_message(
            http,
            CreateMessage::new()
                .content(format!("💥 Kênh đã được làm mới bởi <@{}>.", author.get()))
                .allowed_mentions(CreateAllowedMentions::new()),
        )
        .await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snowflake_parsing_handles_mentions_and_rejects_garbage() {
        assert_eq!(parse_snowflake("<@123>"), Some(123));
        assert_eq!(parse_snowflake("<@!456>"), Some(456));
        assert_eq!(parse_snowflake("<@&789>"), Some(789));
        assert_eq!(parse_snowflake("<#42>"), Some(42));
        assert_eq!(parse_snowflake("555"), Some(555));
        assert_eq!(parse_snowflake("0"), None);
        assert_eq!(parse_snowflake("abc"), None);
        assert_eq!(parse_snowflake("<@>"), None);
    }

    #[test]
    fn custom_emoji_parsing() {
        assert_eq!(
            parse_custom_emoji("<:kai:123>"),
            Some(("kai".into(), 123, false))
        );
        assert_eq!(
            parse_custom_emoji("<a:dance:99>"),
            Some(("dance".into(), 99, true))
        );
        assert_eq!(parse_custom_emoji("😀"), None);
        assert_eq!(parse_custom_emoji("<:x:abc>"), None);
        assert_eq!(parse_custom_emoji("<::5>"), None);
    }

    #[test]
    fn nuke_requires_same_user_to_confirm_within_window() {
        let pending = Mutex::new(HashMap::new());
        let now = Instant::now();
        let key = (1, 2);
        assert_eq!(
            nuke_step(&pending, key, 10, true, now),
            NukeStep::Armed,
            "chưa arm thì xác nhận không có tác dụng"
        );
        assert_eq!(nuke_step(&pending, key, 10, false, now), NukeStep::Armed);
        assert_eq!(
            nuke_step(&pending, key, 11, true, now),
            NukeStep::Armed,
            "người khác không được xác nhận"
        );
        assert_eq!(nuke_step(&pending, key, 11, false, now), NukeStep::Armed);
        assert_eq!(
            nuke_step(&pending, key, 11, true, now + Duration::from_secs(61)),
            NukeStep::Armed,
            "quá hạn"
        );
        assert_eq!(nuke_step(&pending, key, 10, false, now), NukeStep::Armed);
        assert_eq!(
            nuke_step(&pending, key, 10, true, now + Duration::from_secs(5)),
            NukeStep::Confirmed
        );
        assert_eq!(
            nuke_step(&pending, key, 10, true, now + Duration::from_secs(6)),
            NukeStep::Armed,
            "dùng một lần"
        );
    }

    #[test]
    fn nuke_pending_map_is_bounded() {
        let pending = Mutex::new(HashMap::new());
        let now = Instant::now();
        for i in 0..(NUKE_MAX_PENDING as u64 + 50) {
            nuke_step(&pending, (i, i), 1, false, now);
        }
        assert!(pending.lock().unwrap().len() <= NUKE_MAX_PENDING);
    }

    #[test]
    fn utility_command_set_is_exactly_the_live_ones() {
        for c in [
            "serverinfo",
            "userinfo",
            "avatar",
            "roleinfo",
            "channelinfo",
            "perms",
            "emojiinfo",
        ] {
            assert!(is_live_utility(c));
        }
        assert!(!is_live_utility("ping"));
    }
}
