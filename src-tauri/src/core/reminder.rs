// feat: 实现上课提醒调度与去重
//! 上课提醒调度（纯逻辑层，与 Tauri 运行时解耦，可独立单元测试）。
//!
//! 规则（已确认）：
//! - 课前 N 分钟提醒一次，所有课程共用同一个提前分钟数（settings.reminder_minutes）。
//! - 上课开始时再提醒一次（settings.remind_on_start）。
//! - 休息时段、周末、节假日（停课日）不提醒。
//! - 恢复运行后只提示「当前课 + 下一节课」，其余已过事件抑制补发。
//!
//! 去重与水位由 `ReminderScheduler` 维护：事件带日期化 key，触发后标记已发，
//! 跨天自动清理旧 key，避免集合无限增长。

use chrono::{NaiveDate, NaiveTime, Timelike};
use std::collections::HashSet;

use super::conflict::{day_courses, weekday_of};
use super::model::{AppData, Course, TimeSlot};
use super::schedule::{parse_time, period_slot};
use super::term::is_holiday;

/// 提醒类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReminderKind {
    /// 课前提前提醒
    Before,
    /// 上课开始提醒
    Start,
}

/// 一条提醒事件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderEvent {
    /// 去重键（含日期，跨天自然失效）
    pub key: String,
    pub kind: ReminderKind,
    pub course: Course,
    pub slot: TimeSlot,
    /// 触发时刻（当天本地时间）
    pub fire_time: NaiveTime,
}

/// 时刻转当天分钟数（0..1440）。
fn minutes(t: NaiveTime) -> i32 {
    t.hour() as i32 * 60 + t.minute() as i32
}

/// 分钟数转时刻；负数表示提醒落在前一天，返回 None 不生成（交由前一天处理）。
fn time_from_minutes(m: i32) -> Option<NaiveTime> {
    if m < 0 {
        return None;
    }
    NaiveTime::from_hms_opt((m / 60) as u32, (m % 60) as u32, 0)
}

/// 构造去重键：日期 + 星期/节次/班级/科目 + 类型。
fn event_key(date: &NaiveDate, c: &Course, kind: ReminderKind) -> String {
    format!(
        "{}|{}|{}|{}|{}|{:?}",
        date.format("%Y-%m-%d"),
        c.weekday,
        c.period,
        c.class,
        c.subject,
        kind
    )
}

/// 恢复补发的去重键：使用独立前缀，避免占用正常课前/上课提醒的去重位。
/// 否则冷启动时补发「下一节课」会把它本该在到点时触发的课前提醒抵消掉。
fn resume_key(date: &NaiveDate, c: &Course) -> String {
    format!(
        "resume|{}|{}|{}|{}|{}",
        date.format("%Y-%m-%d"),
        c.weekday,
        c.period,
        c.class,
        c.subject
    )
}

/// 生成某天全部提醒事件（不去重、不判断已发）。
///
/// 周末、节假日返回空；课程节次超出作息范围时跳过该节。
pub fn events_for_day(data: &AppData, date: NaiveDate) -> Vec<ReminderEvent> {
    if is_holiday(&data.term, date) || weekday_of(&date).is_none() {
        return vec![];
    }
    let early = data.settings.reminder_minutes as i32;
    let mut out = Vec::new();

    for scheduled in day_courses(data, date) {
        let slot = match period_slot(data, scheduled.course.period) {
            Some(s) => s.clone(),
            None => continue,
        };
        let start = match parse_time(&slot.start) {
            Some(t) => t,
            None => continue,
        };

        if data.settings.remind_on_start {
            out.push(ReminderEvent {
                key: event_key(&date, &scheduled.course, ReminderKind::Start),
                kind: ReminderKind::Start,
                course: scheduled.course.clone(),
                slot: slot.clone(),
                fire_time: start,
            });
        }
        if let Some(before) = time_from_minutes(minutes(start) - early) {
            out.push(ReminderEvent {
                key: event_key(&date, &scheduled.course, ReminderKind::Before),
                kind: ReminderKind::Before,
                course: scheduled.course,
                slot,
                fire_time: before,
            });
        }
    }
    out
}

/// 恢复运行补发：只返回「当前正在上的课」与「下一节课」各一条，其余不补发。
///
/// 与 `remind_on_start` 无关——恢复时旨在告知"现在/马上是什么课"。
pub fn resume_events(data: &AppData, date: NaiveDate, now: NaiveTime) -> Vec<ReminderEvent> {
    if is_holiday(&data.term, date) || weekday_of(&date).is_none() {
        return vec![];
    }
    let now_m = minutes(now);
    let early = data.settings.reminder_minutes as i32;

    let mut current: Option<(Course, TimeSlot)> = None;
    let mut next: Option<(Course, TimeSlot)> = None;
    let mut next_start_m = i32::MAX;

    for scheduled in day_courses(data, date) {
        let slot = match period_slot(data, scheduled.course.period) {
            Some(s) => s.clone(),
            None => continue,
        };
        let (start, end) = match (parse_time(&slot.start), parse_time(&slot.end)) {
            (Some(s), Some(e)) => (s, e),
            _ => continue,
        };
        let s_m = minutes(start);
        let e_m = minutes(end);

        if now_m >= s_m && now_m < e_m {
            current = Some((scheduled.course.clone(), slot.clone()));
        }
        if s_m > now_m && s_m < next_start_m {
            next_start_m = s_m;
            next = Some((scheduled.course, slot));
        }
    }

    let mut out = Vec::new();
    if let Some((course, slot)) = current {
        out.push(ReminderEvent {
            key: resume_key(&date, &course),
            kind: ReminderKind::Start,
            course,
            slot,
            fire_time: now,
        });
    }
    if let Some((course, slot)) = next {
        let start_m = minutes(parse_time(&slot.start).unwrap_or(slot_start_fallback()));
        // 下一节课前提醒尚未到点则用 Before，否则用 Start
        let kind = if start_m - early > now_m {
            ReminderKind::Before
        } else {
            ReminderKind::Start
        };
        out.push(ReminderEvent {
            key: resume_key(&date, &course),
            kind,
            course,
            slot,
            fire_time: now,
        });
    }
    out
}

/// 兜底时刻（00:00），仅当作息时段格式异常时用于排序，不会真正发送。
fn slot_start_fallback() -> NaiveTime {
    NaiveTime::from_hms_opt(0, 0, 0).unwrap()
}

/// 生成通知文案：(标题, 正文)。
pub fn notification_text(event: &ReminderEvent) -> (String, String) {
    let class_subject = format!("{} · {}", event.course.class, event.course.subject);
    match event.kind {
        ReminderKind::Before => (
            format!("课前提醒：{}", class_subject),
            format!("{} {} 开始，请准备上课", event.slot.name, event.slot.start),
        ),
        ReminderKind::Start => (
            format!("上课提醒：{}", class_subject),
            format!("{} 现在开始（{}—{}）", event.slot.name, event.slot.start, event.slot.end),
        ),
    }
}

/// 提醒调度器：维护已发集合与冷启动水位，供后端循环调用。
pub struct ReminderScheduler {
    fired: HashSet<String>,
    bootstrapped: bool,
}

impl Default for ReminderScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl ReminderScheduler {
    pub fn new() -> Self {
        Self {
            fired: HashSet::new(),
            bootstrapped: false,
        }
    }

    /// 冷启动：把截至 now 已到点的事件全部标记已发（抑制补发），
    /// 再返回「当前课 + 下一节」作为恢复提醒。
    pub fn bootstrap(&mut self, data: &AppData, date: NaiveDate, now: NaiveTime) -> Vec<ReminderEvent> {
        let now_m = minutes(now);
        for event in events_for_day(data, date) {
            if minutes(event.fire_time) <= now_m {
                self.fired.insert(event.key);
            }
        }
        self.bootstrapped = true;

        let resume = resume_events(data, date, now);
        for event in &resume {
            self.fired.insert(event.key.clone());
        }
        resume
    }

    /// 常规 tick：返回所有已到点、且尚未触发过的事件；触发后即刻标记。
    pub fn tick(&mut self, data: &AppData, date: NaiveDate, now: NaiveTime) -> Vec<ReminderEvent> {
        if !self.bootstrapped {
            return self.bootstrap(data, date, now);
        }
        let now_m = minutes(now);
        let mut due = Vec::new();
        for event in events_for_day(data, date) {
            if minutes(event.fire_time) <= now_m && !self.fired.contains(&event.key) {
                self.fired.insert(event.key.clone());
                due.push(event);
            }
        }
        self.prune(date);
        due
    }

    /// 跨天清理：只保留当天 key，防止集合无限增长。
    fn prune(&mut self, date: NaiveDate) {
        let prefix = date.format("%Y-%m-%d").to_string();
        self.fired.retain(|key| key.starts_with(&prefix));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::Course;

    fn data(remind_start: bool, early: u32) -> AppData {
        let mut d = AppData::default();
        d.term.name = "测试学期".into();
        d.courses = vec![
            Course { weekday: 1, period: 0, class: "一1班".into(), subject: "语文".into() },
            Course { weekday: 1, period: 1, class: "一2班".into(), subject: "语文".into() },
        ];
        d.settings.remind_on_start = remind_start;
        d.settings.reminder_minutes = early;
        d
    }

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    // 2026-09-07 是周一
    fn monday() -> NaiveDate {
        NaiveDate::parse_from_str("2026-09-07", "%Y-%m-%d").unwrap()
    }

    #[test]
    fn before_and_start_events_generated() {
        let d = data(true, 5);
        let events = events_for_day(&d, monday());
        // 2 节课 × (课前 + 开始) = 4 条
        assert_eq!(events.len(), 4);
        assert!(events.iter().any(|e| e.kind == ReminderKind::Before && e.fire_time == t(8, 15)));
        assert!(events.iter().any(|e| e.kind == ReminderKind::Start && e.fire_time == t(8, 20)));
    }

    #[test]
    fn start_disabled_only_before() {
        let d = data(false, 10);
        let events = events_for_day(&d, monday());
        assert_eq!(events.len(), 2);
        assert!(events.iter().all(|e| e.kind == ReminderKind::Before));
        assert!(events.iter().any(|e| e.fire_time == t(8, 10)));
    }

    #[test]
    fn weekend_and_holiday_no_events() {
        let mut d = data(true, 5);
        let sat = NaiveDate::parse_from_str("2026-09-12", "%Y-%m-%d").unwrap();
        assert!(events_for_day(&d, sat).is_empty());
        d.term.holidays.push("2026-09-07".into());
        assert!(events_for_day(&d, monday()).is_empty());
    }

    #[test]
    fn resume_reports_current_and_next_only() {
        let d = data(true, 5);
        // 08:30 处于第一节(08:20-09:00)，下一节 09:20
        let resume = resume_events(&d, monday(), t(8, 30));
        assert_eq!(resume.len(), 2);
        let current = &resume[0];
        assert_eq!(current.course.period, 0);
        // 10:00 已过所有课，只可能无课
        let late = resume_events(&d, monday(), t(10, 0));
        assert!(late.is_empty());
    }

    #[test]
    fn scheduler_dedups_and_suppresses_past_on_bootstrap() {
        let d = data(true, 5);
        let mut s = ReminderScheduler::new();
        // 冷启动于 08:30：当前课+下一节恢复提醒，08:15/08:20 已过事件被抑制
        let resume = s.bootstrap(&d, monday(), t(8, 30));
        assert_eq!(resume.len(), 2);
        let again = s.tick(&d, monday(), t(8, 30));
        assert!(again.is_empty(), "恢复提醒后不应重复触发");
        // 09:15 下一节课前提醒（09:20-5）应触发，且只有一条
        let due = s.tick(&d, monday(), t(9, 15));
        assert_eq!(due.len(), 1);
        assert!(due[0].course.class == "一2班");
        assert!(s.tick(&d, monday(), t(9, 15)).is_empty(), "同一事件不应重复");
    }

    #[test]
    fn notification_text_is_readable() {
        let d = data(true, 5);
        let events = events_for_day(&d, monday());
        let (title, body) = notification_text(&events[0]);
        assert!(title.contains("一1班"));
        assert!(!body.is_empty());
    }
}
