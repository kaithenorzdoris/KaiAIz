use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::json;

const BUSINESS_COMMAND_ALIASES: &[(&str, &str)] = &[
    ("createcompany", "ctytao"),
    ("nganh", "nganhnghe"),
    ("dsnganh", "nganhnghe"),
    ("doinhanh", "chonnganh"),
    ("tuyen", "tuyennv"),
    ("tuyennhanvien", "tuyennv"),
    ("saatua", "baotri"),
    ("tuye", "baotri"),
    ("nvcty", "nhanviencty"),
    ("bienche", "nhanviencty"),
    ("invest", "ctydautu"),
    ("dividend", "ctycotuc"),
    ("sellcompany", "ctyban"),
    ("kinhdoanh", "lamvieccty"),
    ("chaycty", "lamvieccty"),
    ("ngaycty", "lamvieccty"),
    ("npc", "bannpc"),
    ("banquocte", "bannpc"),
    ("hdqt", "chuonhhdt"),
    ("chuhdt", "chuonhhdt"),
    ("bauct", "bautich"),
    ("baucdt", "bautich"),
    ("ctytt", "ctytongquan"),
    ("ctyinfo2", "ctytongquan"),
    ("bankrupt", "phasan"),
    ("saphang", "phasan"),
    ("thuengoai", "hopdong"),
    ("hopdongcty", "hopdong"),
    ("hopdongcuacongty", "dshopdong"),
    ("thautom", "sapnha"),
    ("muacty", "sapnha"),
    ("uudai", "cpuudai"),
    ("cpcodinh", "cpuudai"),
    ("cpuudaitoi", "danhchicpuudai"),
    ("ipos", "niemyet"),
    ("listsan", "niemyet"),
    ("giacty", "giacpcty"),
    ("vaydoanhnghiep", "vaycty"),
    ("vayct", "vaycty"),
    ("trannocongty", "trannocty"),
    ("tronohoc", "trannocty"),
    ("nohoccty", "nocty"),
    ("congno", "nocty"),
    ("capcpnhanvien", "esop"),
    ("esopcty", "esop"),
    ("danhsachesopcty", "danhsachesop"),
    ("datgia", "datgiacp"),
    ("tranhgia", "datgiacp"),
    ("huydatgia", "huygia"),
    ("rutdatgia", "huygia"),
    ("danhsachdatgia", "dsdatgia"),
    ("dsgia", "dsdatgia"),
    ("baocaotc", "baocaocty"),
    ("bctc", "baocaocty"),
    ("thuephainv", "thuedailai"),
    ("thuelainganhang", "thuedailai"),
];
const AI_COMMAND_ALIASES: &[(&str, &str)] = &[
    ("confirm", "xacnhan"),
    ("dongy", "xacnhan"),
    ("ok", "xacnhan"),
    ("huyyeucau", "huyxacnhan"),
    ("tuchoai", "huyxacnhan"),
    ("yeucau", "duyety"),
    ("cho", "duyety"),
    ("lochinhh", "kehoach"),
    ("roadmap", "kehoach"),
    ("xemlo", "xemkehoach"),
    ("chitiet", "xemkehoach"),
    ("duyetlo", "chaykehoach"),
    ("chaylo", "chaykehoach"),
    ("huylo", "huykehoach"),
    ("xoaykehoach", "huykehoach"),
    ("lichkehoach", "datlich"),
    ("hove", "datlich"),
    ("dslich", "danhsachlich"),
    ("huylichkehoach", "huylich"),
    ("chayngay", "chaylich"),
    ("tinhcach", "mood"),
    ("image", "taoanh"),
    ("veanh", "taoanh"),
    ("history", "aimemory"),
    ("memory", "aimemory"),
    ("aimenu", "menu"),
    ("aistats", "stats"),
];
const ECONOMY_COMMAND_ALIASES: &[(&str, &str)] = &[
    ("bj", "blackjack"),
    ("balance", "cash"),
    ("bal", "cash"),
    ("money", "cash"),
    ("deposit", "dep"),
    ("withdraw", "with"),
    ("rut", "with"),
    ("give", "pay"),
    ("chuyentien", "pay"),
    ("diemdanh", "daily"),
    ("lamviec", "work"),
    ("job", "work"),
    ("tx", "taixiu"),
    ("cl", "chanle"),
    ("oddeven", "chanle"),
    ("cf", "coinflip"),
    ("dongxu", "coinflip"),
    ("xucxac", "dice"),
    ("slot", "slots"),
    ("quayhu", "slots"),
    ("bc", "baucua"),
    ("oantuti", "rps"),
    ("ott", "rps"),
    ("thongkegame", "gamestats"),
    ("gstats", "gamestats"),
    ("bxhgame", "topgame"),
    ("gametop", "topgame"),
];
const UTILITY_COMMAND_ALIASES: &[(&str, &str)] = &[
    ("resetcuocdoi", "reset"),
    ("vaymua", "reset"),
    ("calc", "math"),
    ("calculate", "math"),
    ("timecode", "timestamp"),
    ("hex", "color"),
    ("h", "help"),
    ("commands", "help"),
    ("cmds", "help"),
    ("sysinfo", "status"),
    ("sys", "status"),
    ("info", "status"),
    ("addbot", "invite"),
    ("chon", "choose"),
    ("8b", "8ball"),
    ("boi", "8ball"),
    ("vote", "poll"),
    ("binhchon", "poll"),
    ("aboutkai", "botinfo"),
    ("kaiinfo", "botinfo"),
    ("warns", "warnings"),
    ("xoa", "purge"),
    ("clear", "purge"),
];
const CAREER_COMMAND_ALIASES: &[(&str, &str)] = &[
    ("hocvan", "truonghoc"),
    ("school", "truonghoc"),
    ("enroll", "nhaphoc"),
    ("dangkyhoc", "nhaphoc"),
    ("graduate", "totnghiep"),
    ("jobboard", "vieclam"),
    ("tuyendung", "vieclam"),
    ("apply", "ungtuyen"),
    ("xinlung", "ungtuyen"),
    ("promote", "thangchuc"),
    ("resign", "nghiviec"),
    ("thoiviec", "nghiviec"),
    ("cv", "hoso"),
    ("career", "hoso"),
];
const REALWORLD_COMMAND_ALIASES: &[(&str, &str)] = &[
    ("chotroi", "giatham"),
    ("market", "giatham"),
    ("buyitem", "muadi"),
    ("pantry", "tudon"),
    ("eat", "an"),
    ("bangkyla", "laisuat"),
    ("savingsplans", "laisuat"),
    ("guitietkiem", "moso"),
    ("opensavings", "moso"),
    ("tattoan", "rutso"),
    ("withdrawsavings", "rutso"),
    ("sotietkiem", "socuatoi"),
    ("mysavings", "socuatoi"),
    ("topmoney", "top"),
    ("daigia", "top"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandDefinition {
    pub name: String,
    pub description: String,
    pub category: String,
    pub guild_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandDispatch {
    pub command: String,
    pub recognized: bool,
    pub guild_only: bool,
    pub category: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandOutcome {
    pub ok: bool,
    pub command: String,
    pub category: String,
    pub guild_only: bool,
    pub message: String,
    #[serde(skip)]
    pub image_attachment: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandContext {
    pub user_id: Option<u64>,
    pub channel_id: Option<u64>,
    pub guild_id: Option<u64>,
    pub mentioned_user_ids: Vec<u64>,
    pub image_data_urls: Vec<String>,
    pub is_admin: bool,
    pub is_mod: bool,
    pub payload: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeContext {
    pub user_id: Option<u64>,
    pub guild_id: Option<u64>,
    pub payload: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatibilityRequest {
    pub protocol_version: u16,
    pub request_id: String,
    pub command: String,
    pub context: BridgeContext,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatibilityResponse {
    pub protocol_version: u16,
    pub request_id: String,
    pub outcome: CommandOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandHandler {
    Diagnostics,
    Economy,
    Ai,
    Profile,
    Admin,
    Business,
    Utility,
    Career,
    RealWorld,
    Love,
    Unknown,
}

impl CommandHandler {
    pub fn from_category(category: &str) -> Self {
        match category {
            "ops" => Self::Diagnostics,
            "economy" => Self::Economy,
            "ai" => Self::Ai,
            "profile" => Self::Profile,
            "admin" => Self::Admin,
            "business" => Self::Business,
            "utility" => Self::Utility,
            "career" => Self::Career,
            "realworld" => Self::RealWorld,
            "love" => Self::Love,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct CommandRegistry {
    commands: Vec<CommandDefinition>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, name: &str, description: &str, category: &str, guild_only: bool) {
        if self.commands.iter().any(|item| item.name == name) {
            return;
        }

        self.commands.push(CommandDefinition {
            name: name.to_string(),
            description: description.to_string(),
            category: category.to_string(),
            guild_only,
        });
    }

    pub fn register_many<I>(&mut self, commands: I)
    where
        I: IntoIterator<Item = CommandDefinition>,
    {
        for command in commands {
            self.register(
                &command.name,
                &command.description,
                &command.category,
                command.guild_only,
            );
        }
    }

    pub fn contains(&self, name: &str) -> bool {
        self.commands.iter().any(|item| item.name == name)
    }

    pub fn get(&self, name: &str) -> Option<&CommandDefinition> {
        self.commands.iter().find(|item| item.name == name)
    }

    pub fn commands(&self) -> &[CommandDefinition] {
        &self.commands
    }

    pub fn dispatch(&self, name: &str, payload: &str) -> CommandDispatch {
        let normalized = name.trim();
        let resolved = self
            .get(normalized)
            .or_else(|| {
                let lowercase = normalized.to_ascii_lowercase();
                self.commands()
                    .iter()
                    .find(|item| item.name.eq_ignore_ascii_case(&lowercase))
            })
            .or_else(|| {
                let canonical = BUSINESS_COMMAND_ALIASES
                    .iter()
                    .find(|(alias, _)| alias.eq_ignore_ascii_case(normalized))
                    .map(|(_, canonical)| *canonical)
                    .or_else(|| {
                        AI_COMMAND_ALIASES
                            .iter()
                            .find(|(alias, _)| alias.eq_ignore_ascii_case(normalized))
                            .map(|(_, canonical)| *canonical)
                    })
                    .or_else(|| {
                        ECONOMY_COMMAND_ALIASES
                            .iter()
                            .find(|(alias, _)| alias.eq_ignore_ascii_case(normalized))
                            .map(|(_, canonical)| *canonical)
                    })
                    .or_else(|| {
                        UTILITY_COMMAND_ALIASES
                            .iter()
                            .find(|(alias, _)| alias.eq_ignore_ascii_case(normalized))
                            .map(|(_, canonical)| *canonical)
                    })
                    .or_else(|| {
                        CAREER_COMMAND_ALIASES
                            .iter()
                            .find(|(alias, _)| alias.eq_ignore_ascii_case(normalized))
                            .map(|(_, canonical)| *canonical)
                    })
                    .or_else(|| {
                        REALWORLD_COMMAND_ALIASES
                            .iter()
                            .find(|(alias, _)| alias.eq_ignore_ascii_case(normalized))
                            .map(|(_, canonical)| *canonical)
                    })?;
                self.get(canonical)
            });

        match resolved {
            Some(command) => CommandDispatch {
                command: command.name.clone(),
                recognized: true,
                guild_only: command.guild_only,
                category: command.category.clone(),
                message: if command.name.eq_ignore_ascii_case("ai") {
                    format!("AI request queued: {}", payload.trim())
                } else {
                    format!(
                        "Command '{}' accepted for category '{}'",
                        command.name, command.category
                    )
                },
            },
            None => CommandDispatch {
                command: normalized.to_string(),
                recognized: false,
                guild_only: false,
                category: "unknown".to_string(),
                message: format!(
                    "Unknown command '{}'; not registered in the runtime registry.",
                    normalized
                ),
            },
        }
    }
}

pub fn default_commands() -> Vec<CommandDefinition> {
    let mut commands = vec![
        CommandDefinition {
            name: "diagnostics".to_string(),
            description: "System health and diagnostics".to_string(),
            category: "ops".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "economy".to_string(),
            description: "Economy overview".to_string(),
            category: "economy".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "ai".to_string(),
            description: "AI chat and assistant actions".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "clearai".to_string(),
            description: "Clear your saved AI conversation history".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "aimemory".to_string(),
            description: "Inspect your private saved AI memory".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "mood".to_string(),
            description: "Choose your personal AI response style".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "menu".to_string(),
            description: "Show AI commands and features".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "stats".to_string(),
            description: "Show your saved AI memory statistics".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "taoanh".to_string(),
            description: "Generate an image from a prompt using OpenAI Images".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "forget".to_string(),
            description: "Clear your saved AI conversation history".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "duyety".to_string(),
            description: "List your pending AI actions".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "xacnhan".to_string(),
            description: "Confirm one of your pending AI actions".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "huyxacnhan".to_string(),
            description: "Cancel one or all of your pending AI actions".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "kehoach".to_string(),
            description: "List your pending AI plans".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "xemkehoach".to_string(),
            description: "Inspect one of your pending AI plans".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "chaykehoach".to_string(),
            description: "Dry-run or explicitly execute one of your plans".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "huykehoach".to_string(),
            description: "Cancel one of your pending AI plans".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "datlich".to_string(),
            description: "Schedule an AI plan to run automatically".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "danhsachlich".to_string(),
            description: "List your enabled AI schedules".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "huylich".to_string(),
            description: "Cancel one of your AI schedules".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "chaylich".to_string(),
            description: "Run one of your AI schedules immediately".to_string(),
            category: "ai".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "profile".to_string(),
            description: "User profile summary".to_string(),
            category: "profile".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "admin".to_string(),
            description: "Administrative controls".to_string(),
            category: "admin".to_string(),
            guild_only: true,
        },
        CommandDefinition {
            name: "backup".to_string(),
            description: "Tạo bản sao lưu SQLite trực tuyến và kiểm tra toàn vẹn".to_string(),
            category: "system".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "reset".to_string(),
            description: "Reset tài khoản bằng xác nhận hai nút, có lịch sử và cooldown"
                .to_string(),
            category: "utility".to_string(),
            guild_only: false,
        },
        CommandDefinition {
            name: "jobs".to_string(),
            description: "Xem trạng thái hàng đợi scheduler nền".to_string(),
            category: "system".to_string(),
            guild_only: false,
        },
    ];
    commands.extend(
        [
            (
                "cash",
                "View wallet and bank balances for yourself or a member.",
            ),
            ("dep", "Move wallet funds into your bank."),
            ("with", "Move bank funds into your wallet."),
            ("pay", "Transfer wallet funds to another member."),
            ("daily", "Claim daily reward (24h cooldown, streak bonus)."),
            ("work", "Work a shift for income (15m cooldown)."),
            (
                "taixiu",
                "Play Tài Xỉu (3 dice, 1.92x). Usage: taixiu <amount> <tai/xiu>",
            ),
            (
                "chanle",
                "Play Chẵn Lẻ (1-100, 1.92x). Usage: chanle <amount> <chan/le>",
            ),
            (
                "coinflip",
                "Flip a coin (1.90x). Usage: coinflip <amount> <ngua/sap>",
            ),
            (
                "dice",
                "Roll dice 1v1 against KaiAI (2.0x). Usage: dice <amount>",
            ),
            ("slots", "Spin Kai Slots (up to 15x). Usage: slots <amount>"),
            (
                "baucua",
                "Play Bầu Cua (up to 4x). Usage: baucua <amount> <bau/cua/tom/ca/ga/nai>",
            ),
            (
                "rps",
                "Play Rock-Paper-Scissors (1.95x). Usage: rps <amount> <keo/bua/bao>",
            ),
            ("blackjack", "Chơi Blackjack bằng tiền ví."),
            ("roulette", "Chơi roulette bằng tiền ví."),
            ("fish", "Câu cá và nhận thưởng."),
            ("mine", "Đào mỏ và nhận tài nguyên/tiền."),
            ("crime", "Thực hiện phi vụ trộm cắp có rủi ro."),
            ("duangua", "Đua ngựa có cược bằng tiền ví."),
            ("bongda", "Dự đoán bóng đá có cược bằng tiền ví."),
            (
                "gamestats",
                "View your personal game statistics, win rate, and net profit.",
            ),
            ("topgame", "Leaderboard of top game profit earners."),
            (
                "top",
                "Leaderboard of top wealthiest members on the server.",
            ),
        ]
        .into_iter()
        .map(|(name, description)| CommandDefinition {
            name: name.to_string(),
            description: description.to_string(),
            category: "economy".to_string(),
            guild_only: false,
        }),
    );
    commands.extend(
        [
            (
                "truonghoc",
                "Check education status, degree catalog, and tuition fees.",
            ),
            (
                "nhaphoc",
                "Enroll in an academic degree program (bachelor, master, doctor).",
            ),
            (
                "totnghiep",
                "Graduate and receive your official degree after studying.",
            ),
            (
                "vieclam",
                "Browse job board and career profession requirements.",
            ),
            (
                "ungtuyen",
                "Apply for an open career profession matching your degree.",
            ),
            ("thangchuc", "Seek career promotion to the next tier."),
            ("nghiviec", "Resign from current job."),
            (
                "hoso",
                "View your comprehensive career CV, degree, salary, and reputation.",
            ),
        ]
        .into_iter()
        .map(|(name, description)| CommandDefinition {
            name: name.to_string(),
            description: description.to_string(),
            category: "career".to_string(),
            guild_only: false,
        }),
    );
    commands.extend(
        [
            ("giatham", "Check today's real grocery and market prices."),
            ("muadi", "Buy groceries or necessities into your pantry."),
            (
                "tudon",
                "Inspect items stored in your food pantry and expiration dates.",
            ),
            (
                "an",
                "Eat meals to recover health, energy, and reputation (max 3/day).",
            ),
            (
                "laisuat",
                "View bank term savings deposit interest rates catalog.",
            ),
            (
                "moso",
                "Open a term savings account (1m to 36m) to earn bank interest.",
            ),
            (
                "rutso",
                "Withdraw and settle a term savings account with accrued interest.",
            ),
            ("socuatoi", "List all active savings accounts owned by you."),
        ]
        .into_iter()
        .map(|(name, description)| CommandDefinition {
            name: name.to_string(),
            description: description.to_string(),
            category: "realworld".to_string(),
            guild_only: false,
        }),
    );
    commands.extend(
        [
            ("math", "Safely evaluate a bounded arithmetic expression."),
            (
                "timestamp",
                "Convert an ISO 8601 date to a Discord timestamp.",
            ),
            ("color", "Inspect a six-digit HEX color."),
            ("random", "Choose a random integer from a bounded range."),
            (
                "id",
                "Show your Discord user ID or a mentioned member's ID.",
            ),
            (
                "inviteinfo",
                "Parse an invite code without joining or fetching it.",
            ),
            ("help", "List Rust command handlers or inspect one command."),
            (
                "status",
                "Show Rust runtime status and registered command counts.",
            ),
            ("uptime", "Show how long the Rust runtime has been running."),
            ("ping", "Confirm that the Rust runtime is responding."),
            (
                "invite",
                "Show the bot invite link with limited permissions.",
            ),
        ]
        .into_iter()
        .map(|(name, description)| CommandDefinition {
            name: name.to_string(),
            description: description.to_string(),
            category: "utility".to_string(),
            guild_only: false,
        }),
    );
    commands.extend(
        [
            (
                "phasan",
                "Check bankruptcy status and liquidate eligible companies.",
            ),
            ("hopdong", "Buy a seven-day company service contract."),
            ("dshopdong", "View a company's service contract."),
            (
                "sapnha",
                "Buy another company's shares and attempt a takeover.",
            ),
            ("cpuudai", "Buy preferred shares using your wallet."),
            ("danhchicpuudai", "List a company's preferred shareholders."),
            ("niemyet", "List an eligible company on the market."),
            (
                "giacpcty",
                "View listed-company price and financial summary.",
            ),
            ("vaycty", "Borrow from the system pool for a company."),
            ("trannocty", "Repay company debt from the chair's wallet."),
            ("nocty", "View a company's debt."),
            ("esop", "Grant new shares to an active company employee."),
            ("danhsachesop", "List employee ESOP grants."),
            ("datgiacp", "Place a bid secured by wallet escrow."),
            ("huygia", "Cancel the latest active bid and reclaim escrow."),
            ("dsdatgia", "List active bids."),
            ("baocaocty", "View a company financial report."),
            ("thuedailai", "Explain the savings-interest tax rule."),
            (
                "ctytao",
                "Create a company using wallet funds as its initial capital.",
            ),
            (
                "ctyinfo",
                "View company ownership, share price, cash, and holders.",
            ),
            (
                "ctydautu",
                "Invest wallet funds in newly issued company shares.",
            ),
            ("ctycotuc", "Distribute company cash to its shareholders."),
            ("ctyban", "Sell company ownership to another user."),
            ("nganhnghe", "List supported company industries."),
            ("chonnganh", "Set a company's industry."),
            (
                "tuyennv",
                "Hire a company employee and pay the signing bonus.",
            ),
            ("baotri", "Remove an employee from a company roster."),
            ("nhanviencty", "List a company's staff and salaries."),
            ("bannpc", "Sell company shares to the company treasury NPC."),
            (
                "chuonhhdt",
                "View the company board chair and leading shareholders.",
            ),
            (
                "bautich",
                "Vote for a shareholder to chair the company board.",
            ),
            (
                "ctytongquan",
                "View a company's capital, staff, and financial overview.",
            ),
            (
                "lamvieccty",
                "Run a company's daily revenue, payroll, tax, and repricing cycle.",
            ),
        ]
        .into_iter()
        .map(|(name, description)| CommandDefinition {
            name: name.to_string(),
            description: description.to_string(),
            category: "business".to_string(),
            guild_only: false,
        }),
    );
    commands.extend(
        [
            (
                "choose",
                "Choose randomly between options separated by | or comma.",
            ),
            ("roll", "Roll dice in NdM format (e.g. 2d6)."),
            ("8ball", "Ask the magic 8-ball a question."),
            ("say", "Make the bot repeat a message."),
            ("embed", "Create a clean formatted embed message."),
            (
                "poll",
                "Create a quick poll (question | option1 | option2).",
            ),
            ("afk", "Set or clear your AFK status."),
            ("botinfo", "Show detailed information about KaiAI."),
            ("health", "Check database, AI provider, and runtime health."),
            (
                "giveaway",
                "Tạo giveaway, ghi danh và chọn người thắng công bằng.",
            ),
            ("remind", "Tạo nhắc nhở bền vững qua scheduler."),
            ("rank", "Xem cấp độ và kinh nghiệm."),
            ("levels", "Xem bảng xếp hạng cấp độ."),
            ("suggest", "Gửi đề xuất (admin dùng `suggest list` để xem)."),
            (
                "ticketsetup",
                "Mở ticket hỗ trợ riêng tư: ticketsetup [chủ đề].",
            ),
            (
                "ticketclose",
                "Đóng ticket hiện tại (chủ ticket hoặc admin).",
            ),
            ("gjoin", "Tham gia giveaway đang diễn ra: gjoin <id>."),
            ("serverinfo", "Xem thông tin server."),
            ("userinfo", "Xem thông tin người dùng."),
            ("avatar", "Xem avatar người dùng."),
            ("roleinfo", "Xem thông tin vai trò."),
            ("channelinfo", "Xem thông tin kênh."),
            ("perms", "Kiểm tra quyền."),
            ("emojiinfo", "Xem thông tin emoji."),
            ("announce", "Gửi thông báo chuẩn."),
            ("countdown", "Bắt đầu đếm ngược."),
            (
                "restore",
                "Khôi phục database từ bản sao lưu bằng xác nhận hai bước.",
            ),
            ("resetinfo", "Admin xem lịch sử reset của người dùng."),
        ]
        .into_iter()
        .map(|(name, description)| CommandDefinition {
            name: name.to_string(),
            description: description.to_string(),
            category: "utility".to_string(),
            guild_only: false,
        }),
    );
    commands.push(CommandDefinition {
        name: "love".to_string(),
        description: "Love & marriage system (profile, marry, divorce, daily, work, date, top)."
            .to_string(),
        category: "love".to_string(),
        guild_only: false,
    });
    commands.extend(
        [
            ("warn", "Warn a member and record a moderation case."),
            ("warnings", "List moderation warnings for a member."),
            ("delwarn", "Delete a moderation warning by case ID."),
            ("cases", "List recent moderation cases in this server."),
            ("kick", "Kick a member from the server."),
            ("ban", "Ban a member from the server."),
            ("unban", "Unban a user by ID."),
            ("mute", "Timeout a member for a number of minutes."),
            ("unmute", "Remove timeout from a member."),
            ("purge", "Bulk delete recent messages in this channel."),
            ("lock", "Lock the current channel for @everyone."),
            ("unlock", "Unlock the current channel for @everyone."),
            ("slowmode", "Set channel slowmode delay in seconds."),
            ("clean", "Dọn tin nhắn gần đây (mặc định 10, tối đa 100)."),
            (
                "nuke",
                "Xóa và tạo lại kênh hiện tại (cần xác nhận trong 60 giây).",
            ),
        ]
        .into_iter()
        .map(|(name, description)| CommandDefinition {
            name: name.to_string(),
            description: description.to_string(),
            category: "admin".to_string(),
            guild_only: true,
        }),
    );
    commands
}

pub async fn sync_commands(
    registry: &CommandRegistry,
    guild_id: Option<u64>,
) -> Result<serde_json::Value> {
    let scope = match guild_id {
        Some(id) => format!("guild:{id}"),
        None => "global".to_string(),
    };

    let payload = json!({
        "scope": scope,
        "commands": registry.commands().iter().map(|command| {
            json!({
                "name": command.name,
                "description": command.description,
                "category": command.category,
                "guild_only": command.guild_only,
            })
        }).collect::<Vec<_>>()
    });

    tracing::info!(
        "syncing {} Discord command definitions to {}",
        registry.commands().len(),
        payload["scope"].as_str().unwrap_or("unknown")
    );
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::{
        default_commands, sync_commands, CommandRegistry, AI_COMMAND_ALIASES,
        BUSINESS_COMMAND_ALIASES, ECONOMY_COMMAND_ALIASES, UTILITY_COMMAND_ALIASES,
    };

    #[test]
    fn registry_deduplicates_names() {
        let mut registry = CommandRegistry::new();
        registry.register("diagnostics", "first", "ops", false);
        registry.register("diagnostics", "second", "ops", true);

        assert_eq!(registry.commands().len(), 1);
        assert!(registry.contains("diagnostics"));
        assert!(!registry.get("diagnostics").unwrap().guild_only);
    }

    #[test]
    fn default_commands_cover_core_runtime_surface() {
        let commands = default_commands();
        let names = commands
            .iter()
            .map(|cmd| cmd.name.as_str())
            .collect::<Vec<_>>();

        assert!(names.contains(&"diagnostics"));
        assert!(names.contains(&"economy"));
        assert!(names.contains(&"cash"));
        assert!(names.contains(&"dep"));
        assert!(names.contains(&"with"));
        assert!(names.contains(&"pay"));
        assert!(names.contains(&"math"));
        assert!(names.contains(&"timestamp"));
        assert!(names.contains(&"color"));
        assert!(names.contains(&"random"));
        assert!(names.contains(&"id"));
        assert!(names.contains(&"inviteinfo"));
        assert!(names.contains(&"help"));
        assert!(names.contains(&"status"));
        assert!(names.contains(&"uptime"));
        assert!(names.contains(&"ping"));
        assert!(names.contains(&"invite"));
        assert!(names.contains(&"ai"));
        assert!(names.contains(&"duyety"));
        assert!(names.contains(&"xacnhan"));
        assert!(names.contains(&"huyxacnhan"));
        assert!(names.contains(&"kehoach"));
        assert!(names.contains(&"xemkehoach"));
        assert!(names.contains(&"chaykehoach"));
        assert!(names.contains(&"huykehoach"));
        assert!(names.contains(&"mood"));
        assert!(names.contains(&"menu"));
        assert!(names.contains(&"stats"));
        assert!(names.contains(&"taoanh"));
        assert!(names.contains(&"datlich"));
        assert!(names.contains(&"danhsachlich"));
        assert!(names.contains(&"huylich"));
        assert!(names.contains(&"chaylich"));
        assert!(names.contains(&"profile"));
        assert!(names.contains(&"admin"));
        assert!(names.contains(&"phasan"));
        assert!(names.contains(&"niemyet"));
        assert!(names.contains(&"vaycty"));
        assert!(names.contains(&"ctyinfo"));
        assert!(names.contains(&"ctydautu"));
        assert!(names.contains(&"ctycotuc"));
        assert!(names.contains(&"ctyban"));
        let python_business_commands = [
            "ctytao",
            "ctyinfo",
            "ctydautu",
            "ctycotuc",
            "ctyban",
            "nganhnghe",
            "chonnganh",
            "tuyennv",
            "baotri",
            "nhanviencty",
            "lamvieccty",
            "bannpc",
            "chuonhhdt",
            "bautich",
            "ctytongquan",
            "phasan",
            "hopdong",
            "dshopdong",
            "sapnha",
            "cpuudai",
            "danhchicpuudai",
            "niemyet",
            "giacpcty",
            "vaycty",
            "trannocty",
            "nocty",
            "esop",
            "danhsachesop",
            "datgiacp",
            "huygia",
            "dsdatgia",
            "baocaocty",
            "thuedailai",
        ];
        for command in python_business_commands {
            assert!(
                names.contains(&command),
                "Python business command {command} must be registered in Rust"
            );
        }
    }

    #[tokio::test]
    async fn sync_commands_emits_registry_payload() {
        let mut registry = CommandRegistry::new();
        registry.register_many(default_commands());

        let payload = sync_commands(&registry, Some(42))
            .await
            .expect("payload should be generated");
        let scope = payload["scope"].as_str().expect("scope should exist");
        assert_eq!(scope, "guild:42");

        let names = payload["commands"]
            .as_array()
            .expect("json array should exist")
            .iter()
            .map(|value| value["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>();

        assert!(names.contains(&"ai".to_string()));
        assert!(names.contains(&"admin".to_string()));
    }

    #[test]
    fn dispatch_recognizes_known_and_unknown_commands() {
        let mut registry = CommandRegistry::new();
        registry.register_many(default_commands());

        let known = registry.dispatch("AI", "Summarize the project");
        assert!(known.recognized);
        assert_eq!(known.category, "ai");

        let unknown = registry.dispatch("does-not-exist", "ignored");
        assert!(!unknown.recognized);
        assert_eq!(unknown.category, "unknown");
    }

    #[test]
    fn ai_confirmation_aliases_resolve_to_registered_commands() {
        let mut registry = CommandRegistry::new();
        registry.register_many(default_commands());

        for (alias, canonical) in AI_COMMAND_ALIASES {
            let result = registry.dispatch(alias, "");
            assert!(result.recognized, "alias {alias} should be recognized");
            assert_eq!(result.command, *canonical);
        }
    }

    #[test]
    fn economy_aliases_resolve_to_canonical_commands() {
        let mut registry = CommandRegistry::new();
        registry.register_many(default_commands());

        for (alias, canonical) in ECONOMY_COMMAND_ALIASES {
            let result = registry.dispatch(alias, "");
            assert!(result.recognized, "alias {alias} should be recognized");
            assert_eq!(result.command, *canonical);
        }
    }

    #[test]
    fn utility_aliases_resolve_to_canonical_commands() {
        let mut registry = CommandRegistry::new();
        registry.register_many(default_commands());

        for (alias, canonical) in UTILITY_COMMAND_ALIASES {
            let result = registry.dispatch(alias, "");
            assert!(result.recognized, "alias {alias} should be recognized");
            assert_eq!(result.command, *canonical);
        }
    }

    #[test]
    fn dispatch_resolves_business_aliases_to_canonical_commands() {
        let mut registry = CommandRegistry::new();
        registry.register_many(default_commands());

        let expected_python_aliases = [
            ("createcompany", "ctytao"),
            ("nganh", "nganhnghe"),
            ("dsnganh", "nganhnghe"),
            ("doinhanh", "chonnganh"),
            ("tuyen", "tuyennv"),
            ("tuyennhanvien", "tuyennv"),
            ("saatua", "baotri"),
            ("tuye", "baotri"),
            ("nvcty", "nhanviencty"),
            ("bienche", "nhanviencty"),
            ("invest", "ctydautu"),
            ("dividend", "ctycotuc"),
            ("sellcompany", "ctyban"),
            ("kinhdoanh", "lamvieccty"),
            ("chaycty", "lamvieccty"),
            ("ngaycty", "lamvieccty"),
            ("npc", "bannpc"),
            ("banquocte", "bannpc"),
            ("hdqt", "chuonhhdt"),
            ("chuhdt", "chuonhhdt"),
            ("bauct", "bautich"),
            ("baucdt", "bautich"),
            ("ctytt", "ctytongquan"),
            ("ctyinfo2", "ctytongquan"),
        ];
        for alias in expected_python_aliases {
            assert!(
                BUSINESS_COMMAND_ALIASES.contains(&alias),
                "Python alias {} must map to {}",
                alias.0,
                alias.1
            );
        }

        for (alias, canonical) in BUSINESS_COMMAND_ALIASES {
            let result = registry.dispatch(alias, "company|value");
            assert!(result.recognized, "alias {alias} should be recognized");
            assert_eq!(result.command, *canonical, "alias {alias} target");
        }

        let mixed_case = registry.dispatch("TRONOHOC", "Company A|1000");
        assert!(mixed_case.recognized);
        assert_eq!(mixed_case.command, "trannocty");
        assert!(
            registry
                .commands()
                .iter()
                .all(|command| !BUSINESS_COMMAND_ALIASES
                    .iter()
                    .any(|(alias, _)| command.name == *alias)),
            "legacy aliases must not become separately synchronized slash commands"
        );
    }

    #[test]
    fn dispatch_resolves_ai_mood_and_schedule_aliases() {
        let mut registry = CommandRegistry::new();
        registry.register_many(default_commands());

        assert_eq!(registry.dispatch("tinhcach", "").command, "mood");
        assert_eq!(registry.dispatch("aimenu", "").command, "menu");
        assert_eq!(registry.dispatch("aistats", "").command, "stats");
        assert_eq!(registry.dispatch("image", "prompt").command, "taoanh");
        assert_eq!(registry.dispatch("lichkehoach", "daily").command, "datlich");
        assert_eq!(registry.dispatch("dslich", "").command, "danhsachlich");
        assert_eq!(registry.dispatch("chayngay", "1").command, "chaylich");
    }

    #[test]
    fn no_duplicate_command_names_or_aliases() {
        let specs = default_commands();
        let mut names = std::collections::HashSet::new();
        for spec in &specs {
            let key = spec.name.to_ascii_lowercase();
            assert!(
                names.insert(key.clone()),
                "Duplicate canonical command name detected: {key}"
            );
        }

        let mut aliases = std::collections::HashSet::new();
        for (alias, canonical) in BUSINESS_COMMAND_ALIASES
            .iter()
            .chain(AI_COMMAND_ALIASES.iter())
            .chain(ECONOMY_COMMAND_ALIASES.iter())
        {
            let alias_lower = alias.to_ascii_lowercase();
            assert!(
                !names.contains(&alias_lower),
                "Alias '{alias_lower}' (->{canonical}) collides with canonical command name"
            );
            assert!(
                aliases.insert(alias_lower.clone()),
                "Duplicate alias '{alias_lower}' detected"
            );
        }
    }
}

#[cfg(test)]
mod catalog_docs_tests {
    use super::*;
    use std::collections::{BTreeMap, HashSet};

    fn render_commands_markdown(commands: &[CommandDefinition]) -> String {
        let mut by_category: BTreeMap<&str, Vec<&CommandDefinition>> = BTreeMap::new();
        for command in commands {
            by_category
                .entry(command.category.as_str())
                .or_default()
                .push(command);
        }
        let mut out = String::from(
            "# Danh mục lệnh KaiAI\n\n> File này được **sinh tự động** từ `default_commands()` và được test kiểm tra.\n> Cập nhật bằng: `UPDATE_DOCS=1 cargo test -p kai-discord catalog_matches_docs`.\n\n",
        );
        out.push_str(&format!(
            "Tổng cộng **{}** lệnh. Dùng prefix (`!`, `.`, `?`) hoặc slash `/`. Gõ `!help` để xem hướng dẫn trong Discord.\n",
            commands.len()
        ));
        for (category, mut list) in by_category {
            list.sort_by(|a, b| a.name.cmp(&b.name));
            out.push_str(&format!("\n## {category} ({})\n", list.len()));
            for command in list {
                let scope = if command.guild_only {
                    " *(chỉ trong server)*"
                } else {
                    ""
                };
                out.push_str(&format!(
                    "- `{}` — {}{scope}\n",
                    command.name,
                    command.description.trim()
                ));
            }
        }
        out
    }

    #[test]
    fn command_names_are_unique_and_documented() {
        let commands = default_commands();
        let mut seen = HashSet::new();
        for command in &commands {
            assert!(
                seen.insert(command.name.to_lowercase()),
                "lệnh trùng tên: {}",
                command.name
            );
            assert!(
                !command.description.trim().is_empty(),
                "thiếu mô tả: {}",
                command.name
            );
        }
    }

    #[test]
    fn catalog_matches_docs() {
        let rendered = render_commands_markdown(&default_commands());
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/COMMANDS.md");
        if std::env::var_os("UPDATE_DOCS").is_some() {
            std::fs::write(&path, &rendered).unwrap();
            return;
        }
        let current = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        assert_eq!(
            current, rendered,
            "docs/COMMANDS.md đã cũ. Chạy: UPDATE_DOCS=1 cargo test -p kai-discord catalog_matches_docs"
        );
    }
}
