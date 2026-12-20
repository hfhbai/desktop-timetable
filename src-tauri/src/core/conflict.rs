// feat: 实现换课撞课冲突检查
//! 冲突检查：核心业务规则。
//!
//! 已确认的冲突规则（首期）：
//! 1. 老师不撞课 —— 同一老师、同一节次只能上一个班。
//! 2. 班级不撞课 —— 同一班级、同一节次只能有一门课。
//!
//! 本机为单用户，自己的课老师标识统一为 `"我"`；
//! 导入的教师课表老师标识为教师姓名。两类数据用统一的「带老师标签的课程」
//! 结构做检查，避免两套逻辑。

use std::collections::HashMap;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

use super::model::{Adjustment, AdjustmentKind, AdjustmentStatus, AppData, Course, TeacherSchedule};

/// 冲突类型。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConflictKind {
    /// 老师撞课：同一老师同一节次多个班
    TeacherOverlap,
    /// 班级撞课：同一班级同一节次多门课
    ClassOverlap,
}

impl ConflictKind {
    pub fn label(&self) -> &'static str {
        match self {
            ConflictKind::TeacherOverlap => "老师撞课",
            ConflictKind::ClassOverlap => "班级撞课",
        }
    }
}

/// 一条冲突记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conflict {
    pub kind: ConflictKind,
    /// 涉及的日期（临时调整的冲突带日期；固定课表冲突为 None）
    pub date: Option<String>,
    /// 星期几 1..5
    pub weekday: u8,
    /// 节次序号
    pub period: usize,
    /// 老师标识
    pub teacher: String,
    /// 班级
    pub class: String,
    /// 人类可读描述
    pub message: String,
}

/// 带老师标签的课程，用于统一检查。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledCourse {
    pub teacher: String,
    pub course: Course,
}

impl ScheduledCourse {
    /// 由自己的课程构造（老师 = "我"）。
    pub fn mine(course: Course) -> Self {
        Self { teacher: "我".into(), course }
    }
    /// 由教师课表构造。
    pub fn of(teacher: &str, course: Course) -> Self {
        Self { teacher: teacher.into(), course }
    }
}

/// 分组键：同一 (星期, 节次) 属于同一「时间槽」。
fn slot_key(wd: u8, period: usize) -> (u8, usize) {
    (wd, period)
}

/// 检查一组课程内部的冲突。
///
/// 规则：同一时间槽内，
/// - 同一老师出现 ≥2 次 → 老师撞课；
/// - 同一班级出现 ≥2 次 → 班级撞课。
pub fn check_conflicts(
    courses: &[ScheduledCourse],
    date: Option<String>,
) -> Vec<Conflict> {
    let mut conflicts: Vec<Conflict> = Vec::new();

    // 按 (weekday, period) 分组
    let mut by_slot: HashMap<(u8, usize), Vec<&ScheduledCourse>> = HashMap::new();
    for sc in courses {
        let key = slot_key(sc.course.weekday, sc.course.period);
        by_slot.entry(key).or_default().push(sc);
    }

    for ((wd, period), group) in by_slot {
        if group.len() < 2 {
            continue;
        }

        // 老师撞课：同老师出现多次
        let mut teacher_count: HashMap<&str, Vec<&ScheduledCourse>> = HashMap::new();
        for sc in &group {
            teacher_count.entry(sc.teacher.as_str()).or_default().push(sc);
        }
        for (teacher, tcs) in &teacher_count {
            if tcs.len() >= 2 {
                for tc in tcs {
                    conflicts.push(Conflict {
                        kind: ConflictKind::TeacherOverlap,
                        date: date.clone(),
                        weekday: wd,
                        period,
                        teacher: teacher.to_string(),
                        class: tc.course.class.clone(),
                        message: format!(
                            "老师撞课：{} 在星期{}第{}节同时安排于多个班级",
                            teacher,
                            weekday_cn(wd),
                            period + 1
                        ),
                    });
                }
            }
        }

        // 班级撞课：同班级出现多次
        let mut class_count: HashMap<&str, Vec<&ScheduledCourse>> = HashMap::new();
        for sc in &group {
            class_count.entry(sc.course.class.as_str()).or_default().push(sc);
        }
        for (class, ccs) in &class_count {
            if ccs.len() >= 2 {
                for cc in ccs {
                    conflicts.push(Conflict {
                        kind: ConflictKind::ClassOverlap,
                        date: date.clone(),
                        weekday: wd,
                        period,
                        teacher: cc.teacher.clone(),
                        class: class.to_string(),
                        message: format!(
                            "班级撞课：{} 在星期{}第{}节被安排了多门课",
                            class,
                            weekday_cn(wd),
                            period + 1
                        ),
                    });
                }
            }
        }
    }

    // 按完整身份字段排序与去重：同一老师/班级在同一时间槽的多条重复才合并，
    // 不同班级、不同老师、不同日期的冲突必须各自保留（旧版按 message 去重会丢失班级粒度）。
    conflicts.sort_by(|a, b| {
        (
            a.date.as_deref().unwrap_or(""),
            a.weekday,
            a.period,
            a.kind.label(),
            a.teacher.as_str(),
            a.class.as_str(),
        )
            .cmp(&(
                b.date.as_deref().unwrap_or(""),
                b.weekday,
                b.period,
                b.kind.label(),
                b.teacher.as_str(),
                b.class.as_str(),
            ))
    });
    conflicts.dedup_by(|a, b| {
        a.kind == b.kind
            && a.date == b.date
            && a.weekday == b.weekday
            && a.period == b.period
            && a.teacher == b.teacher
            && a.class == b.class
    });
    conflicts
}

fn weekday_cn(wd: u8) -> &'static str {
    match wd {
        1 => "一",
        2 => "二",
        3 => "三",
        4 => "四",
        5 => "五",
        _ => "?",
    }
}

/// 把某日期（考虑临时调整）映射到星期几；无效日期返回 None。
pub fn weekday_of(date: &NaiveDate) -> Option<u8> {
    let wd = date.weekday().num_days_from_monday() as u8 + 1; // 1..7
    if (1..=5).contains(&wd) {
        Some(wd)
    } else {
        None
    }
}

/// 应用临时调整，得到某日期的完整课程列表（老师=我）。
///
/// 逻辑：先取固定课表中该星期几的课程，再按调整记录替换/新增。
pub fn day_courses(data: &AppData, date: NaiveDate) -> Vec<ScheduledCourse> {
    let wd = match weekday_of(&date) {
        Some(w) => w,
        None => return vec![], // 周末无课
    };
    let date_str = date.format("%Y-%m-%d").to_string();

    let mut courses: Vec<Course> = data
        .courses
        .iter()
        .filter(|c| c.weekday == wd)
        .cloned()
        .collect();

    // 应用当天相关的调整（跳过已撤销）
    for adj in data.adjustments.iter().filter(|a| {
        a.date == date_str && a.status != AdjustmentStatus::Revoked
    }) {
        match adj.kind {
            AdjustmentKind::Swap => {
                // 移除原课，加入新安排
                if let Some(from) = &adj.from {
                    courses.retain(|c| !(c.weekday == from.weekday && c.period == from.period && c.class == from.class));
                }
                courses.push(adj.to.clone());
            }
            AdjustmentKind::Extra => {
                courses.push(adj.to.clone());
            }
            AdjustmentKind::Cancel => {
                if let Some(from) = &adj.from {
                    courses.retain(|c| !(c.weekday == from.weekday && c.period == from.period && c.class == from.class));
                }
            }
        }
    }

    courses.into_iter().map(ScheduledCourse::mine).collect()
}

/// 检查某日期自己课表（固定 + 调整后）的冲突。
pub fn check_day(data: &AppData, date: NaiveDate) -> Vec<Conflict> {
    let courses = day_courses(data, date);
    check_conflicts(&courses, Some(date.format("%Y-%m-%d").to_string()))
}

/// 检查导入的教师课表内部冲突。
pub fn check_teacher_schedule(ts: &TeacherSchedule) -> Vec<Conflict> {
    let courses: Vec<ScheduledCourse> = ts
        .courses
        .iter()
        .cloned()
        .map(|c| ScheduledCourse::of(&ts.teacher, c))
        .collect();
    check_conflicts(&courses, None)
}

/// 检查换课/顶课是否引入新冲突。
///
/// 将调整应用到指定日期后，检查自己课表是否出现老师撞课或班级撞课。
/// 可选地对照教师课表，检查是否与某位老师的班级冲突。
pub fn check_adjustment(
    data: &AppData,
    adjustment: &Adjustment,
    reference_teachers: &[TeacherSchedule],
) -> Vec<Conflict> {
    let date = match NaiveDate::parse_from_str(&adjustment.date, "%Y-%m-%d") {
        Ok(d) => d,
        Err(_) => return vec![],
    };

    // 临时构造一个「应用了该调整」的数据副本用于检查
    let mut clone = data.clone();
    // 移除同 id 的旧调整，加入新调整
    clone.adjustments.retain(|a| a.id != adjustment.id);
    clone.adjustments.push(adjustment.clone());

    let mut conflicts = check_day(&clone, date);

    // 对照教师课表：目标节次/班级是否与其他老师的课冲突。
    // 关键：先把对方课表应用到该日期的状态——包括已记录的临时互换，
    // 以及本次调整本身（若对方正是换课对象，其让出的那节课不应算冲突）。
    let wd = match weekday_of(&date) {
        Some(w) => w,
        None => return conflicts,
    };
    let date_str = date.format("%Y-%m-%d").to_string();
    for ts in reference_teachers {
        // 对方在该日期调整后的课程（固定课 + 已生效的临时调整）
        let mut effective: Vec<Course> = ts
            .courses
            .iter()
            .filter(|c| c.weekday == wd)
            .cloned()
            .collect();
        for adj in ts
            .adjustments
            .iter()
            .filter(|a| a.date == date_str && a.status != AdjustmentStatus::Revoked)
        {
            apply_adjustment(&mut effective, adj);
        }
        // 本次互换：若对方就是换课对象，把对方让出的课移除、加入我方原课（镜像）。
        // to 是从对方课表选出的那节课（对方让出），from 是我方原课（对方接手）。
        if adjustment.kind == AdjustmentKind::Swap
            && adjustment.other_teacher.as_deref() == Some(ts.teacher.as_str())
        {
            effective.retain(|c| {
                !(c.weekday == adjustment.to.weekday
                    && c.period == adjustment.to.period
                    && c.class == adjustment.to.class)
            });
            if let Some(from) = &adjustment.from {
                effective.push(from.clone());
            }
        }

        for tc in &effective {
            if tc.period == adjustment.to.period && tc.class == adjustment.to.class {
                conflicts.push(Conflict {
                    kind: ConflictKind::ClassOverlap,
                    date: Some(adjustment.date.clone()),
                    weekday: wd,
                    period: tc.period,
                    teacher: ts.teacher.clone(),
                    class: tc.class.clone(),
                    message: format!(
                        "班级撞课：{} 老师已在星期{}第{}节为该班排课",
                        ts.teacher,
                        weekday_cn(wd),
                        tc.period + 1
                    ),
                });
            }
        }
    }

    conflicts
}

/// 把一条调整应用到课程列表（与 day_courses 同样的规则）。
fn apply_adjustment(courses: &mut Vec<Course>, adj: &Adjustment) {
    match adj.kind {
        AdjustmentKind::Swap => {
            if let Some(from) = &adj.from {
                courses.retain(|c| {
                    !(c.weekday == from.weekday
                        && c.period == from.period
                        && c.class == from.class)
                });
            }
            courses.push(adj.to.clone());
        }
        AdjustmentKind::Extra => courses.push(adj.to.clone()),
        AdjustmentKind::Cancel => {
            if let Some(from) = &adj.from {
                courses.retain(|c| {
                    !(c.weekday == from.weekday
                        && c.period == from.period
                        && c.class == from.class)
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::SlotKind;

    fn course(wd: u8, period: usize, class: &str, subject: &str) -> Course {
        Course { weekday: wd, period, class: class.into(), subject: subject.into() }
    }

    #[test]
    fn no_conflict_for_distinct_slots() {
        let cs = vec![
            ScheduledCourse::mine(course(1, 0, "一1班", "语文")),
            ScheduledCourse::mine(course(1, 1, "一2班", "语文")),
        ];
        assert!(check_conflicts(&cs, None).is_empty());
    }

    #[test]
    fn teacher_overlap_detected() {
        // 同一老师（我）在周一第1节教两个班 → 老师撞课
        let cs = vec![
            ScheduledCourse::mine(course(1, 0, "一1班", "语文")),
            ScheduledCourse::mine(course(1, 0, "一2班", "数学")),
        ];
        let conflicts = check_conflicts(&cs, None);
        assert!(conflicts.iter().any(|c| c.kind == ConflictKind::TeacherOverlap));
    }

    #[test]
    fn class_overlap_detected() {
        // 同一班级在周一第1节两门课 → 班级撞课
        let cs = vec![
            ScheduledCourse::mine(course(1, 0, "一1班", "语文")),
            ScheduledCourse::mine(course(1, 0, "一1班", "数学")),
        ];
        let conflicts = check_conflicts(&cs, None);
        assert!(conflicts.iter().any(|c| c.kind == ConflictKind::ClassOverlap));
    }

    #[test]
    fn different_teachers_same_slot_no_conflict() {
        // 不同老师同一节次不同班级 → 无冲突
        let cs = vec![
            ScheduledCourse::mine(course(1, 0, "一1班", "语文")),
            ScheduledCourse::of("李老师", course(1, 0, "一2班", "数学")),
        ];
        assert!(check_conflicts(&cs, None).is_empty());
    }

    #[test]
    fn swap_to_empty_slot_is_clean() {
        // 基础：自己周一第1节有课，第2节空；换到第2节无冲突
        let mut data = AppData::default();
        data.courses = vec![course(1, 0, "一1班", "语文")];
        let adj = Adjustment {
            id: "a1".into(),
            date: "2026-09-07".into(), // 2026-09-07 是周一
            kind: AdjustmentKind::Swap,
            from: Some(course(1, 0, "一1班", "语文")),
            to: course(1, 1, "一1班", "语文"),
            other_teacher: None,
            status: AdjustmentStatus::Active,
        };
        let conflicts = check_adjustment(&data, &adj, &[]);
        assert!(conflicts.is_empty(), "换到空节不应有冲突，实际：{:?}", conflicts);
    }

    #[test]
    fn extra_to_occupied_slot_conflicts() {
        // 顶课：第1节已有课，再顶第1节同班 → 冲突
        let mut data = AppData::default();
        data.courses = vec![course(1, 0, "一1班", "语文")];
        let adj = Adjustment {
            id: "a2".into(),
            date: "2026-09-07".into(),
            kind: AdjustmentKind::Extra,
            from: None,
            to: course(1, 0, "一1班", "数学"),
            other_teacher: None,
            status: AdjustmentStatus::Active,
        };
        let conflicts = check_adjustment(&data, &adj, &[]);
        assert!(!conflicts.is_empty(), "顶课占用已有节次应产生冲突");
    }

    #[test]
    fn weekday_mapping() {
        let d = NaiveDate::parse_from_str("2026-09-07", "%Y-%m-%d").unwrap(); // 周一
        assert_eq!(weekday_of(&d), Some(1));
        let d = NaiveDate::parse_from_str("2026-09-12", "%Y-%m-%d").unwrap(); // 周六
        assert_eq!(weekday_of(&d), None);
    }

    #[test]
    fn default_slots_smoke() {
        let data = AppData::default();
        assert_eq!(data.slots.iter().filter(|s| s.kind == SlotKind::Period).count(), 6);
    }

    #[test]
    fn teacher_overlap_keeps_each_class() {
        // P1-6：同一老师同一节撞两个班，两条冲突都要保留（旧版按 message 去重会丢一条）
        let cs = vec![
            ScheduledCourse::mine(course(1, 0, "一1班", "语文")),
            ScheduledCourse::mine(course(1, 0, "一2班", "语文")),
            ScheduledCourse::mine(course(1, 0, "一3班", "语文")),
        ];
        let conflicts = check_conflicts(&cs, None);
        let overlaps: Vec<_> = conflicts
            .iter()
            .filter(|c| c.kind == ConflictKind::TeacherOverlap)
            .collect();
        assert_eq!(overlaps.len(), 3, "三个班应产生三条老师撞课冲突");
        assert_eq!(
            overlaps.iter().map(|c| c.class.as_str()).collect::<std::collections::HashSet<_>>().len(),
            3,
            "三条冲突应覆盖三个不同班级"
        );
    }

    #[test]
    fn swap_with_partner_no_false_conflict() {
        // P1-5：与李老师互换——我方原课(周一1节一1班语文) ↔ 李老师的课(周一3节一5班数学)。
        // 目标节次正是李老师的课，若不考虑互换会误报班级撞课。
        let mut data = AppData::default();
        data.courses = vec![course(1, 0, "一1班", "语文")];
        let li = TeacherSchedule {
            teacher: "李老师".into(),
            subject: "数学".into(),
            classes: vec!["一5班".into()],
            courses: vec![course(1, 2, "一5班", "数学")],
            source: super::super::model::ImportSource::Excel,
            imported_at: "2026-01-01".into(),
            ignore_conflicts: false,
            adjustments: vec![],
        };
        let adj = Adjustment {
            id: "swap1".into(),
            date: "2026-09-07".into(), // 周一
            kind: AdjustmentKind::Swap,
            from: Some(course(1, 0, "一1班", "语文")),
            to: course(1, 2, "一5班", "数学"),
            other_teacher: Some("李老师".into()),
            status: AdjustmentStatus::Active,
        };
        let conflicts = check_adjustment(&data, &adj, &[li]);
        assert!(conflicts.is_empty(), "互换让出的课不应算冲突，实际：{:?}", conflicts);
    }

    #[test]
    fn swap_still_conflicts_with_other_teacher() {
        // 互换对象已让出课，但另一位老师在同一节次同班有课，仍应报冲突
        let mut data = AppData::default();
        data.courses = vec![course(1, 0, "一1班", "语文")];
        let li = TeacherSchedule {
            teacher: "李老师".into(), subject: "数学".into(), classes: vec!["一5班".into()],
            courses: vec![course(1, 2, "一5班", "数学")],
            source: super::super::model::ImportSource::Excel, imported_at: "2026-01-01".into(),
            ignore_conflicts: false, adjustments: vec![],
        };
        let chen = TeacherSchedule {
            teacher: "陈老师".into(), subject: "英语".into(), classes: vec!["一5班".into()],
            courses: vec![course(1, 2, "一5班", "英语")],
            source: super::super::model::ImportSource::Excel, imported_at: "2026-01-01".into(),
            ignore_conflicts: false, adjustments: vec![],
        };
        let adj = Adjustment {
            id: "swap2".into(), date: "2026-09-07".into(), kind: AdjustmentKind::Swap,
            from: Some(course(1, 0, "一1班", "语文")),
            to: course(1, 2, "一5班", "数学"),
            other_teacher: Some("李老师".into()), status: AdjustmentStatus::Active,
        };
        let conflicts = check_adjustment(&data, &adj, &[li, chen]);
        assert!(conflicts.iter().any(|c| c.teacher == "陈老师"), "其他老师的撞课仍应报出");
    }
}
