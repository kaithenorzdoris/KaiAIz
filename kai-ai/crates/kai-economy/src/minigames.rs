//! Trò chơi cược thuần logic (không chạm database): đua ngựa và dự đoán bóng đá.
//!
//! Mọi phép tính tiền dùng số nguyên. Tỷ lệ hoàn trả kỳ vọng cố định 95 % (nhà cái giữ 5 %),
//! được chứng minh bằng test dưới dạng phân số chính xác.

/// Tối đa tiền cược mỗi ván cho các minigame.
pub const MAX_MINIGAME_BET: i64 = 100_000_000;
/// Tỷ lệ hoàn trả kỳ vọng (phần trăm).
pub const RETURN_PERCENT: i128 = 95;

// ───────────────────────── Đua ngựa ─────────────────────────

/// (tên ngựa, xác suất thắng theo %). Tổng = 100.
pub const HORSES: [(&str, u32); 6] = [
    ("Tia Chớp", 30),
    ("Gió Bắc", 25),
    ("Mã Vương", 20),
    ("Sương Mai", 13),
    ("Hắc Phong", 8),
    ("Bạch Long", 4),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceOutcome {
    /// Thứ tự về đích (chỉ số ngựa, 0-based), phần tử đầu là ngựa thắng.
    pub finish_order: Vec<usize>,
    pub picked: usize,
    pub won: bool,
    /// Tiền thay đổi ròng (âm nếu thua).
    pub net: i64,
}

/// Tổng tiền nhận về (gồm cả vốn) nếu thắng, làm tròn xuống.
pub fn horse_gross_payout(bet: i64, horse: usize) -> Option<i64> {
    let weight = i128::from(HORSES.get(horse)?.1);
    let gross = i128::from(bet).checked_mul(RETURN_PERCENT)? / weight;
    i64::try_from(gross).ok()
}

/// Tỷ lệ trả hiển thị dạng x100 (ví dụ 316 = 3,16x).
pub fn horse_odds_x100(horse: usize) -> Option<u32> {
    let weight = HORSES.get(horse)?.1;
    Some((RETURN_PERCENT as u32 * 100) / weight)
}

/// `rolls` cần ít nhất 6 số ngẫu nhiên (u64) đã được lấy từ nguồn an toàn.
pub fn run_horse_race(bet: i64, picked: usize, rolls: &[u64]) -> Option<RaceOutcome> {
    if bet <= 0 || picked >= HORSES.len() || rolls.len() < HORSES.len() {
        return None;
    }
    let mut remaining: Vec<usize> = (0..HORSES.len()).collect();
    let mut finish_order = Vec::with_capacity(HORSES.len());
    let mut roll_index = 0;
    while !remaining.is_empty() {
        let total: u64 = remaining.iter().map(|&h| u64::from(HORSES[h].1)).sum();
        let mut target = rolls[roll_index] % total;
        roll_index += 1;
        let mut chosen_pos = 0;
        for (pos, &h) in remaining.iter().enumerate() {
            let w = u64::from(HORSES[h].1);
            if target < w {
                chosen_pos = pos;
                break;
            }
            target -= w;
        }
        finish_order.push(remaining.remove(chosen_pos));
    }
    let won = finish_order[0] == picked;
    let net = if won {
        horse_gross_payout(bet, picked)?.checked_sub(bet)?
    } else {
        bet.checked_neg()?
    };
    Some(RaceOutcome {
        finish_order,
        picked,
        won,
        net,
    })
}

/// Chấp nhận `1..=6`, hoặc (không dấu) tên ngựa.
pub fn parse_horse_pick(input: &str) -> Option<usize> {
    let token = input.trim().to_lowercase();
    if let Ok(number) = token.parse::<usize>() {
        return (1..=HORSES.len()).contains(&number).then(|| number - 1);
    }
    HORSES
        .iter()
        .position(|(name, _)| strip_marks(&name.to_lowercase()) == strip_marks(&token))
}

// ───────────────────────── Bóng đá ─────────────────────────

/// (tên đội hư cấu, sức mạnh 60–90).
pub const TEAMS: [(&str, i32); 8] = [
    ("Sư Tử Vàng", 88),
    ("Đại Bàng Xanh", 84),
    ("Hổ Đỏ", 80),
    ("Cá Mập Trắng", 76),
    ("Sói Xám", 72),
    ("Báo Đen", 68),
    ("Phượng Hoàng", 64),
    ("Rồng Lửa", 60),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Home,
    Draw,
    Away,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fixture {
    pub home: usize,
    pub away: usize,
    /// Xác suất theo phần nghìn: (chủ nhà, hòa, khách). Tổng = 1000.
    pub permille: (u32, u32, u32),
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Trận đấu hiện tại: cố định theo khung `slot` (ví dụ mỗi 10 phút) để mọi người cùng thấy một trận.
/// Chỉ cặp đấu và tỷ lệ phụ thuộc `slot`; kết quả được bốc ngẫu nhiên an toàn lúc đặt cược.
pub fn fixture_for_slot(slot: u64) -> Fixture {
    let a = splitmix64(slot);
    let home = (a % TEAMS.len() as u64) as usize;
    let mut away = (splitmix64(a) % (TEAMS.len() as u64 - 1)) as usize;
    if away >= home {
        away += 1;
    }
    let diff = TEAMS[home].1 - TEAMS[away].1;
    let home_p = (450 + 8 * diff).clamp(150, 750);
    let away_p = (280 - 6 * diff).clamp(100, 600);
    let draw_p = 1000 - home_p - away_p;
    Fixture {
        home,
        away,
        permille: (home_p as u32, draw_p as u32, away_p as u32),
    }
}

impl Fixture {
    pub fn probability(&self, side: Side) -> u32 {
        match side {
            Side::Home => self.permille.0,
            Side::Draw => self.permille.1,
            Side::Away => self.permille.2,
        }
    }

    /// Tổng nhận về nếu thắng (gồm vốn), làm tròn xuống.
    pub fn gross_payout(&self, bet: i64, side: Side) -> Option<i64> {
        let gross = i128::from(bet)
            .checked_mul(RETURN_PERCENT)?
            .checked_mul(10)?
            / i128::from(self.probability(side));
        i64::try_from(gross).ok()
    }

    pub fn odds_x100(&self, side: Side) -> u32 {
        (RETURN_PERCENT as u32 * 1000) / self.probability(side)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchOutcome {
    pub result: Side,
    pub home_goals: u32,
    pub away_goals: u32,
    pub won: bool,
    pub net: i64,
}

/// `result_roll` quyết định kết quả; `goal_roll` chỉ tạo tỷ số khớp với kết quả đó.
pub fn play_match(
    fixture: &Fixture,
    bet: i64,
    picked: Side,
    result_roll: u64,
    goal_roll: u64,
) -> Option<MatchOutcome> {
    if bet <= 0 {
        return None;
    }
    let point = (result_roll % 1000) as u32;
    let result = if point < fixture.permille.0 {
        Side::Home
    } else if point < fixture.permille.0 + fixture.permille.1 {
        Side::Draw
    } else {
        Side::Away
    };
    let loser = (goal_roll % 3) as u32; // 0..=2 bàn cho đội thua
    let margin = ((goal_roll / 3) % 3) as u32 + 1; // hơn 1..=3 bàn
    let (home_goals, away_goals) = match result {
        Side::Home => (loser + margin, loser),
        Side::Away => (loser, loser + margin),
        Side::Draw => (loser, loser),
    };
    let won = result == picked;
    let net = if won {
        fixture.gross_payout(bet, picked)?.checked_sub(bet)?
    } else {
        bet.checked_neg()?
    };
    Some(MatchOutcome {
        result,
        home_goals,
        away_goals,
        won,
        net,
    })
}

/// Chấp nhận: nha/home/1/chunha, hoa/draw/x/0, khach/away/2 (không phân biệt dấu/hoa thường).
pub fn parse_side(input: &str) -> Option<Side> {
    match strip_marks(&input.trim().to_lowercase()).as_str() {
        "nha" | "chu" | "chunha" | "home" | "1" => Some(Side::Home),
        "hoa" | "draw" | "x" | "0" => Some(Side::Draw),
        "khach" | "away" | "2" => Some(Side::Away),
        _ => None,
    }
}

/// Bỏ dấu tiếng Việt để so khớp lệnh gõ không dấu.
pub fn strip_marks(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'ạ' | 'ả' | 'ã' | 'â' | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ' | 'ă' | 'ằ' | 'ắ'
            | 'ặ' | 'ẳ' | 'ẵ' => 'a',
            'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ' | 'ê' | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ' => {
                'e'
            }
            'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ' => 'i',
            'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ' | 'ô' | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ' | 'ơ' | 'ờ' | 'ớ'
            | 'ợ' | 'ở' | 'ỡ' => 'o',
            'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ' | 'ư' | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ' => {
                'u'
            }
            'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ' => 'y',
            'đ' => 'd',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horse_weights_sum_to_100_and_expected_return_is_at_most_95_percent() {
        assert_eq!(HORSES.iter().map(|h| h.1).sum::<u32>(), 100);
        let bet: i64 = 1_000_000;
        // Người chơi chỉ chọn MỘT ngựa: EV = (w/100) · gross_i, gross làm tròn xuống nên EV ≤ 95 % vốn.
        for (i, (_, w)) in HORSES.iter().enumerate() {
            let gross = i128::from(horse_gross_payout(bet, i).unwrap());
            let ev = i128::from(*w) * gross / 100;
            assert!(
                ev <= 950_000,
                "ngựa {i}: nhà cái không được lỗ kỳ vọng, ev={ev}"
            );
            assert!(
                ev >= 949_000,
                "ngựa {i}: tỷ lệ hoàn trả phải sát 95 %, ev={ev}"
            );
        }
    }

    #[test]
    fn payout_rounds_down_and_never_pays_more_than_fair_odds() {
        assert_eq!(horse_gross_payout(100, 0), Some(316)); // 100*95/30
        assert_eq!(horse_gross_payout(1, 0), Some(3));
        assert_eq!(horse_gross_payout(1_000, 5), Some(23_750)); // 95/4
        assert_eq!(horse_gross_payout(10, 9), None);
        assert_eq!(
            horse_gross_payout(i64::MAX, 5),
            None,
            "tràn i64 phải trả None, không panic"
        );
    }

    #[test]
    fn race_is_a_permutation_and_winner_follows_weighted_roll() {
        let out = run_horse_race(1_000, 0, &[0, 0, 0, 0, 0, 0]).unwrap();
        let mut sorted = out.finish_order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(out.finish_order[0], 0);
        assert!(out.won);
        assert_eq!(out.net, horse_gross_payout(1_000, 0).unwrap() - 1_000);
        // roll = 99 rơi vào dải cuối (Bạch Long, trọng số 4).
        let tail = run_horse_race(1_000, 0, &[99, 0, 0, 0, 0, 0]).unwrap();
        assert_eq!(tail.finish_order[0], 5);
        assert!(!tail.won);
        assert_eq!(tail.net, -1_000);
    }

    #[test]
    fn race_rejects_invalid_input() {
        assert!(run_horse_race(0, 0, &[0; 6]).is_none());
        assert!(run_horse_race(-5, 0, &[0; 6]).is_none());
        assert!(run_horse_race(10, 6, &[0; 6]).is_none());
        assert!(run_horse_race(10, 0, &[0; 3]).is_none());
    }

    #[test]
    fn horse_and_side_parsing_accepts_numbers_names_and_unaccented_text() {
        assert_eq!(parse_horse_pick("1"), Some(0));
        assert_eq!(parse_horse_pick("6"), Some(5));
        assert_eq!(parse_horse_pick("0"), None);
        assert_eq!(parse_horse_pick("7"), None);
        assert_eq!(parse_horse_pick("Tia Chớp"), Some(0));
        assert_eq!(parse_horse_pick("tia chop"), Some(0));
        assert_eq!(parse_horse_pick("bach long"), Some(5));
        assert_eq!(parse_side("Nhà"), Some(Side::Home));
        assert_eq!(parse_side("hòa"), Some(Side::Draw));
        assert_eq!(parse_side("khách"), Some(Side::Away));
        assert_eq!(parse_side("abc"), None);
    }

    #[test]
    fn fixtures_are_deterministic_valid_and_probabilities_sum_to_1000() {
        for slot in 0..2_000u64 {
            let a = fixture_for_slot(slot);
            assert_eq!(a, fixture_for_slot(slot));
            assert_ne!(a.home, a.away);
            let (h, d, w) = a.permille;
            assert_eq!(h + d + w, 1000);
            assert!(
                h >= 150 && d >= 100 && w >= 100,
                "slot {slot}: {:?}",
                a.permille
            );
        }
    }

    #[test]
    fn football_scoreline_matches_the_result_and_payout_is_integer_math() {
        let fx = fixture_for_slot(7);
        for roll in 0..1000u64 {
            for goals in 0..9u64 {
                let m = play_match(&fx, 1_000, Side::Home, roll, goals).unwrap();
                match m.result {
                    Side::Home => assert!(m.home_goals > m.away_goals),
                    Side::Away => assert!(m.home_goals < m.away_goals),
                    Side::Draw => assert_eq!(m.home_goals, m.away_goals),
                }
                if m.won {
                    assert!(
                        m.net > -1_000
                            && m.net == fx.gross_payout(1_000, Side::Home).unwrap() - 1_000
                    );
                } else {
                    assert_eq!(m.net, -1_000);
                }
            }
        }
    }

    #[test]
    fn football_long_run_return_is_close_to_95_percent_without_float() {
        let fx = fixture_for_slot(3);
        let bet = 1_000_000i64;
        for side in [Side::Home, Side::Draw, Side::Away] {
            let mut total_net: i128 = 0;
            for roll in 0..1000u64 {
                total_net += i128::from(play_match(&fx, bet, side, roll, 0).unwrap().net);
            }
            // 1000 điểm đều nhau = đúng phân phối; kỳ vọng ròng = -5 % · bet · 1000 (sai số làm tròn nhỏ).
            let expected = -(i128::from(bet) * 1000 * 5 / 100);
            let slack = i128::from(bet) * 1000 / 100; // 1 %
            assert!(
                (total_net - expected).abs() <= slack,
                "side {side:?}: net={total_net} expected≈{expected}"
            );
        }
    }

    #[test]
    fn play_match_rejects_non_positive_bets() {
        let fx = fixture_for_slot(1);
        assert!(play_match(&fx, 0, Side::Draw, 1, 1).is_none());
        assert!(play_match(&fx, -1, Side::Draw, 1, 1).is_none());
    }
}
