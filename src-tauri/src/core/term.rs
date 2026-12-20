// feat: 实现学期与作息时间管理
//! 学期教学周计算。
//!
//! 规则（已确认）：
//! - 开始日期所在自然周为第 1 教学周，之后每 7 天递增。
//! - 进度 = 已过天数 ÷ 总天数（自然日，不含停课日扣减 [待确认]）。

use chrono::{Datelike, NaiveDate};

use super::model::Term;

/// 计算某日期所在的教学周（从学期开始日期所在自然周算第 1 周）。
/// 返回 0 表示尚未开学。
pub fn teaching_week(term: &Term, date: NaiveDate) -> u32 {
    let start = match NaiveDate::parse_from_str(&term.start_date, "%Y-%m-%d") {
        Ok(d) => d,
        Err(_) => return 0,
    };
    if date < start {
        return 0;
    }
    // 第 1 周 = 开始日期所在自然周（周一起算）
    let start_monday = monday_of(start);
    let date_monday = monday_of(date);
    let weeks = (date_monday - start_monday).num_days() / 7 + 1;
    weeks.max(1) as u32
}

/// 返回某日期所在自然周的周一。
fn monday_of(d: NaiveDate) -> NaiveDate {
    let offset = d.weekday().num_days_from_monday() as i64;
    d - chrono::Duration::days(offset)
}

/// 计算学期进度（0..=100，按自然日）。
pub fn term_progress(term: &Term, today: NaiveDate) -> u32 {
    let start = match NaiveDate::parse_from_str(&term.start_date, "%Y-%m-%d") {
        Ok(d) => d,
        Err(_) => return 0,
    };
    let end = match NaiveDate::parse_from_str(&term.end_date, "%Y-%m-%d") {
        Ok(d) => d,
        Err(_) => return 0,
    };
    if today < start {
        return 0;
    }
    if today > end {
        return 100;
    }
    let total = (end - start).num_days().max(1) as f64;
    let elapsed = (today - start).num_days() as f64;
    ((elapsed / total) * 100.0).round().clamp(0.0, 100.0) as u32
}

/// 判断某日期是否为节假日/停课日。
pub fn is_holiday(term: &Term, date: NaiveDate) -> bool {
    let ds = date.format("%Y-%m-%d").to_string();
    term.holidays.iter().any(|h| h == &ds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(start: &str, end: &str) -> Term {
        Term { name: "t".into(), start_date: start.into(), end_date: end.into(), holidays: vec![] }
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn first_week_is_start_week() {
        let t = term("2026-09-01", "2027-01-20");
        // 2026-09-01 是周二
        assert_eq!(teaching_week(&t, d("2026-09-01")), 1);
        assert_eq!(teaching_week(&t, d("2026-09-04")), 1); // 周五，同一周
        assert_eq!(teaching_week(&t, d("2026-09-07")), 2); // 下周一
        assert_eq!(teaching_week(&t, d("2026-09-14")), 3);
    }

    #[test]
    fn before_start_is_zero() {
        let t = term("2026-09-01", "2027-01-20");
        assert_eq!(teaching_week(&t, d("2026-08-31")), 0);
    }

    #[test]
    fn progress_clamps() {
        let t = term("2026-09-01", "2026-09-10");
        assert_eq!(term_progress(&t, d("2026-08-01")), 0);
        assert_eq!(term_progress(&t, d("2026-12-01")), 100);
        // 9 天总长，第 5 天进度约 50%
        let p = term_progress(&t, d("2026-09-05"));
        assert!(p >= 44 && p <= 56, "进度应约 50%，实际 {}", p);
    }

    #[test]
    fn holiday_detection() {
        let mut t = term("2026-09-01", "2027-01-20");
        t.holidays.push("2026-10-01".into());
        assert!(is_holiday(&t, d("2026-10-01")));
        assert!(!is_holiday(&t, d("2026-10-02")));
    }
}
