// feat: 定义课表数据模型
//! 数据模型：课表应用的全部持久化数据结构。
//! 所有结构体均实现 serde 序列化，直接作为 JSON 文件存储单元。

use serde::{Deserialize, Serialize};

/// 时段类型：节次（上课）或休息（不提醒、不展示）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SlotKind {
    /// 上课节次
    Period,
    /// 休息时段（课间休息、大课间、午休、眼保健操、早读、晚读等）
    Break,
}

/// 作息时段：一天中的一个时间段。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeSlot {
    /// 唯一标识（uuid）
    pub id: String,
    /// 显示名称（如「第一节」「午休」）
    pub name: String,
    /// 类型
    pub kind: SlotKind,
    /// 开始时间 "HH:MM"
    pub start: String,
    /// 结束时间 "HH:MM"
    pub end: String,
}

/// 一门固定课程（周课表条目）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Course {
    /// 星期几，1=周一 .. 5=周五
    pub weekday: u8,
    /// 节次序号（对应 period 类型时段在列表中的顺序，0 起）
    pub period: usize,
    /// 班级名称（如「一年级1班」）
    pub class: String,
    /// 科目名称（如「语文」）
    pub subject: String,
}

/// 临时调整类型。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AdjustmentKind {
    /// 换课：把一节课调到另一个空节
    Swap,
    /// 顶课：在空节临时加课
    Extra,
    /// 撤销：取消原安排（本版可简化为 swap/extra 的取消）
    Cancel,
}

/// 调整状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AdjustmentStatus {
    /// 待上课（已生效但未到日期）
    Pending,
    /// 已生效（当天）
    Active,
    /// 已结束（历史）
    Finished,
    /// 已撤销
    Revoked,
}

/// 一条临时调整记录（换课 / 顶课）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Adjustment {
    /// 唯一标识
    pub id: String,
    /// 调整日期 "YYYY-MM-DD"
    pub date: String,
    /// 类型
    pub kind: AdjustmentKind,
    /// 原安排（换课时为被换走的课；顶课时为 None）
    pub from: Option<Course>,
    /// 新安排
    pub to: Course,
    /// 互换老师（与某老师换课时记录对方；本机单用户仅作展示）
    pub other_teacher: Option<String>,
    /// 状态
    pub status: AdjustmentStatus,
}

/// 导入来源。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportSource {
    /// Excel 模板导入
    Excel,
    /// AI 图片识别
    Ai,
}

/// 一位老师的课表（导入作换课冲突参考）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeacherSchedule {
    /// 老师姓名
    pub teacher: String,
    /// 任教学科
    pub subject: String,
    /// 授课班级列表
    pub classes: Vec<String>,
    /// 该老师的固定课程
    pub courses: Vec<Course>,
    /// 导入来源
    pub source: ImportSource,
    /// 导入时间
    pub imported_at: String,
    /// 是否忽略冲突导入
    pub ignore_conflicts: bool,
    /// 与该老师的临时互换记录（镜像保存，供冲突检查与历史查看）
    #[serde(default)]
    pub adjustments: Vec<Adjustment>,
}

/// 学期定义。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Term {
    /// 学期名称（如「2026—2027 学年第一学期」）
    pub name: String,
    /// 开始日期 "YYYY-MM-DD"
    pub start_date: String,
    /// 结束日期 "YYYY-MM-DD"
    pub end_date: String,
    /// 节假日 / 停课日列表 "YYYY-MM-DD"
    pub holidays: Vec<String>,
}

/// AI 多模态接口配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

/// 应用设置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// 提前提醒分钟数（所有课程共用）
    pub reminder_minutes: u32,
    /// 是否上课开始时再次提醒
    pub remind_on_start: bool,
    /// 开机自动启动
    pub auto_start: bool,
    /// 关闭窗口后最小化到托盘
    pub minimize_to_tray: bool,
    /// 显示桌面悬浮窗
    pub float_window: bool,
    /// 自动检查更新（当前版本已保存设置，更新服务待接入）
    #[serde(default)]
    pub auto_update: bool,
    /// 当前主题（空串 = 默认大地奶茶）
    pub theme: String,
    /// AI 接口配置
    pub ai: AiConfig,
}

/// 应用完整数据：一次保存/加载的根对象。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppData {
    pub term: Term,
    pub slots: Vec<TimeSlot>,
    /// 自己的固定周课表
    pub courses: Vec<Course>,
    pub adjustments: Vec<Adjustment>,
    pub teachers: Vec<TeacherSchedule>,
    pub settings: Settings,
}

impl Default for AppData {
    fn default() -> Self {
        Self {
            term: Term {
                name: "2026—2027 学年第一学期".into(),
                start_date: "2026-09-01".into(),
                end_date: "2027-01-20".into(),
                holidays: vec![],
            },
            slots: default_slots(),
            courses: vec![],
            adjustments: vec![],
            teachers: vec![],
            settings: Settings::default(),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            reminder_minutes: 5,
            remind_on_start: true,
            auto_start: true,
            minimize_to_tray: true,
            float_window: true,
            auto_update: false,
            theme: String::new(),
            ai: AiConfig {
                base_url: String::new(),
                api_key: String::new(),
                model: String::new(),
            },
        }
    }
}

/// 默认作息：周一至周五共用，6 节课 + 若干休息时段。
fn default_slots() -> Vec<TimeSlot> {
    let mut v = Vec::new();
    v.push(TimeSlot { id: "s1".into(), name: "早读".into(), kind: SlotKind::Break, start: "07:40".into(), end: "08:10".into() });
    v.push(TimeSlot { id: "p1".into(), name: "第一节".into(), kind: SlotKind::Period, start: "08:20".into(), end: "09:00".into() });
    v.push(TimeSlot { id: "b1".into(), name: "课间休息".into(), kind: SlotKind::Break, start: "09:00".into(), end: "09:10".into() });
    v.push(TimeSlot { id: "p2".into(), name: "第二节".into(), kind: SlotKind::Period, start: "09:20".into(), end: "10:00".into() });
    v.push(TimeSlot { id: "b2".into(), name: "大课间".into(), kind: SlotKind::Break, start: "10:00".into(), end: "10:30".into() });
    v.push(TimeSlot { id: "p3".into(), name: "第三节".into(), kind: SlotKind::Period, start: "10:30".into(), end: "11:10".into() });
    v.push(TimeSlot { id: "p4".into(), name: "第四节".into(), kind: SlotKind::Period, start: "11:20".into(), end: "12:00".into() });
    v.push(TimeSlot { id: "b3".into(), name: "午休".into(), kind: SlotKind::Break, start: "12:00".into(), end: "14:00".into() });
    v.push(TimeSlot { id: "p5".into(), name: "第五节".into(), kind: SlotKind::Period, start: "14:10".into(), end: "14:50".into() });
    v.push(TimeSlot { id: "b4".into(), name: "眼保健操".into(), kind: SlotKind::Break, start: "14:50".into(), end: "15:05".into() });
    v.push(TimeSlot { id: "p6".into(), name: "第六节".into(), kind: SlotKind::Period, start: "15:15".into(), end: "15:55".into() });
    v
}

impl AppData {
    /// 返回所有「节次」类时段（按顺序），用于节次序号 <-> 时段映射。
    pub fn periods(&self) -> Vec<&TimeSlot> {
        self.slots.iter().filter(|s| s.kind == SlotKind::Period).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_six_periods() {
        let data = AppData::default();
        assert_eq!(data.periods().len(), 6, "默认作息应有 6 个上课节次");
    }

    #[test]
    fn default_slots_are_ordered() {
        let data = AppData::default();
        let periods = data.periods();
        for w in periods.windows(2) {
            assert!(w[0].start < w[1].start, "节次开始时间应递增");
        }
    }
}
