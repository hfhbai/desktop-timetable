// feat: 实现课表查询与排课逻辑
//! 作息与节次计算：根据当前时间定位所在时段，并计算提醒时刻。

use chrono::NaiveTime;

use super::model::{AppData, SlotKind, TimeSlot};

/// 解析 "HH:MM" 为 NaiveTime；失败返回 None。
pub fn parse_time(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s, "%H:%M").ok()
}

/// 将 NaiveTime 格式化为 "HH:MM"。
pub fn format_time(t: NaiveTime) -> String {
    t.format("%H:%M").to_string()
}

/// 判断某时刻是否落在时段内（左闭右开 [start, end)）。
pub fn in_slot(slot: &TimeSlot, time: NaiveTime) -> bool {
    match (parse_time(&slot.start), parse_time(&slot.end)) {
        (Some(s), Some(e)) => time >= s && time < e,
        _ => false,
    }
}

/// 根据当前时刻定位所在时段；返回 (时段序号, 时段引用)。无匹配返回 None。
pub fn current_slot(data: &AppData, now: NaiveTime) -> Option<(usize, &TimeSlot)> {
    data.slots.iter().enumerate().find(|(_, s)| in_slot(s, now))
}

/// 返回某个节次（period 序号）对应的时段。
pub fn period_slot(data: &AppData, period: usize) -> Option<&TimeSlot> {
    data.periods().get(period).copied()
}

/// 计算「上课提醒」的触发时刻：节次开始时间 - 提前分钟数。
/// 返回 NaiveTime；若解析失败返回 None。
pub fn reminder_time(slot: &TimeSlot, minutes_early: u32) -> Option<NaiveTime> {
    let start = parse_time(&slot.start)?;
    Some(start - chrono::Duration::minutes(minutes_early as i64))
}

/// 判断某时段是否为「休息」类（不提醒、不在悬浮窗展示课程）。
pub fn is_break(slot: &TimeSlot) -> bool {
    slot.kind == SlotKind::Break
}

/// 校验作息时段是否合法：
/// 1. 时间格式正确；2. 结束时间晚于开始时间；3. 时段之间按开始时间有序（可选）。
pub fn validate_slots(slots: &[TimeSlot]) -> Result<(), String> {
    for s in slots {
        let start = parse_time(&s.start).ok_or_else(|| format!("时段「{}」开始时间格式错误：{}", s.name, s.start))?;
        let end = parse_time(&s.end).ok_or_else(|| format!("时段「{}」结束时间格式错误：{}", s.name, s.end))?;
        if end <= start {
            return Err(format!("时段「{}」结束时间必须晚于开始时间", s.name));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn parse_and_format_roundtrip() {
        let x = parse_time("08:20").unwrap();
        assert_eq!(format_time(x), "08:20");
    }

    #[test]
    fn in_slot_boundaries() {
        let slot = TimeSlot {
            id: "p1".into(),
            name: "第一节".into(),
            kind: SlotKind::Period,
            start: "08:20".into(),
            end: "09:00".into(),
        };
        assert!(in_slot(&slot, t(8, 20)), "开始时刻应包含");
        assert!(in_slot(&slot, t(8, 59)), "结束前应包含");
        assert!(!in_slot(&slot, t(9, 0)), "结束时刻应排除");
        assert!(!in_slot(&slot, t(8, 19)), "开始前应排除");
    }

    #[test]
    fn reminder_time_is_before_start() {
        let slot = TimeSlot {
            id: "p1".into(),
            name: "第一节".into(),
            kind: SlotKind::Period,
            start: "08:20".into(),
            end: "09:00".into(),
        };
        assert_eq!(reminder_time(&slot, 5), Some(t(8, 15)));
        assert_eq!(reminder_time(&slot, 10), Some(t(8, 10)));
    }

    #[test]
    fn validate_rejects_bad_order() {
        let slots = vec![TimeSlot {
            id: "x".into(),
            name: "坏时段".into(),
            kind: SlotKind::Period,
            start: "10:00".into(),
            end: "09:00".into(),
        }];
        assert!(validate_slots(&slots).is_err());
    }

    #[test]
    fn validate_accepts_good_slots() {
        let slots = AppData::default().slots;
        assert!(validate_slots(&slots).is_ok());
    }
}
