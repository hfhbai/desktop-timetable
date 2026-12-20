// feat: 实现课表数据本地存取逻辑
// 数据层：课表应用的数据模型、持久化与冲突检查。
// 双轨运行：Tauri 环境调用 Rust 命令（文件持久化 + 权威校验）；
// 浏览器环境降级到 localStorage，便于开发预览。
(() => {
  'use strict';

  // 是否运行在 Tauri 桌面环境
  const IS_TAURI = typeof window.__TAURI__ !== 'undefined' && window.__TAURI__.core;

  // Tauri 命令调用封装；浏览器降级走 localStorage mock
  async function invoke(cmd, args) {
    if (IS_TAURI) {
      return window.__TAURI__.core.invoke(cmd, args);
    }
    return mockInvoke(cmd, args || {});
  }

  // ---------- 浏览器降级：localStorage 模拟 ----------
  const LS_KEY = 'desktop-timetable-data';
  async function mockInvoke(cmd, args) {
    switch (cmd) {
      case 'load_data': {
        const raw = localStorage.getItem(LS_KEY);
        return raw ? JSON.parse(raw) : structuredClone(DEFAULT_DATA);
      }
      case 'save_data': {
        localStorage.setItem(LS_KEY, JSON.stringify(args.data));
        return null;
      }
      case 'check_day_conflicts':
        return checkConflicts(args.data, args.date);
      case 'check_adjustment_conflicts':
        return checkAdjustment(args.data, args.adjustment);
      case 'check_teacher_conflicts':
        return checkTeacher(args.teacher);
      case 'teaching_week':
        return teachingWeek(args.term, args.date);
      case 'pick_backup_dir':
        // 浏览器降级：无系统目录对话框，返回 null 触发下载分支
        return null;
      case 'export_backup':
        // 浏览器降级：下载 JSON 文件
        downloadBackup(args.data || await loadData());
        return '已下载备份文件';
      case 'recognize_schedule':
        // 浏览器降级：无真实多模态接口，明确告知，不伪造结果
        throw new Error('浏览器预览模式不支持 AI 识别，请在桌面应用中配置接口后使用');
      case 'set_autostart':
        // 浏览器降级：无系统开机启动能力
        return null;
      default:
        return null;
    }
  }

  // ---------- 默认数据（与 Rust AppData::default 对应，含示例课程） ----------
  const DEFAULT_DATA = {
    term: {
      name: '2026—2027 学年第一学期',
      start_date: '2026-09-01',
      end_date: '2027-01-20',
      holidays: ['2026-10-01', '2026-10-02', '2027-01-01'],
    },
    slots: [
      { id: 's1', name: '早读', kind: 'break', start: '07:40', end: '08:10' },
      { id: 'p1', name: '第一节', kind: 'period', start: '08:20', end: '09:00' },
      { id: 'b1', name: '课间休息', kind: 'break', start: '09:00', end: '09:10' },
      { id: 'p2', name: '第二节', kind: 'period', start: '09:20', end: '10:00' },
      { id: 'b2', name: '大课间', kind: 'break', start: '10:00', end: '10:30' },
      { id: 'p3', name: '第三节', kind: 'period', start: '10:30', end: '11:10' },
      { id: 'p4', name: '第四节', kind: 'period', start: '11:20', end: '12:00' },
      { id: 'b3', name: '午休', kind: 'break', start: '12:00', end: '14:00' },
      { id: 'p5', name: '第五节', kind: 'period', start: '14:10', end: '14:50' },
      { id: 'b4', name: '眼保健操', kind: 'break', start: '14:50', end: '15:05' },
      { id: 'p6', name: '第六节', kind: 'period', start: '15:15', end: '15:55' },
    ],
    // 自己的固定周课表（示例：一年级语文老师）
    courses: [
      { weekday: 1, period: 0, class: '一年级1班', subject: '语文' },
      { weekday: 1, period: 1, class: '一年级2班', subject: '语文' },
      { weekday: 1, period: 2, class: '一年级3班', subject: '语文' },
      { weekday: 1, period: 3, class: '一年级1班', subject: '语文' },
      { weekday: 2, period: 0, class: '一年级2班', subject: '语文' },
      { weekday: 2, period: 1, class: '一年级3班', subject: '语文' },
      { weekday: 2, period: 2, class: '一年级1班', subject: '语文' },
      { weekday: 3, period: 0, class: '一年级3班', subject: '语文' },
      { weekday: 3, period: 1, class: '一年级1班', subject: '语文' },
      { weekday: 3, period: 3, class: '一年级2班', subject: '语文' },
      { weekday: 4, period: 0, class: '一年级1班', subject: '语文' },
      { weekday: 4, period: 2, class: '一年级2班', subject: '语文' },
      { weekday: 5, period: 1, class: '一年级3班', subject: '语文' },
      { weekday: 5, period: 2, class: '一年级2班', subject: '语文' },
    ],
    adjustments: [],
    teachers: [
      {
        teacher: '李老师', subject: '数学', classes: ['一年级1班', '一年级5班'],
        courses: [
          { weekday: 1, period: 0, class: '一年级1班', subject: '数学' },
          { weekday: 1, period: 1, class: '一年级5班', subject: '数学' },
        ],
        source: 'excel', imported_at: '2026-12-18 16:42', ignore_conflicts: false, adjustments: [],
      },
      {
        teacher: '陈老师', subject: '英语', classes: ['一年级2班', '一年级3班'],
        courses: [
          { weekday: 1, period: 0, class: '一年级2班', subject: '英语' },
          { weekday: 1, period: 1, class: '一年级3班', subject: '英语' },
        ],
        source: 'ai', imported_at: '2026-12-18 15:18', ignore_conflicts: false, adjustments: [],
      },
    ],
    settings: {
      reminder_minutes: 5,
      remind_on_start: true,
      auto_start: true,
      minimize_to_tray: true,
      float_window: true,
      auto_update: false,
      theme: '',
      ai: { base_url: '', api_key: '', model: '' },
    },
  };

  // ---------- 数据读写 ----------
  async function loadData() {
    return invoke('load_data');
  }
  async function saveData(data) {
    return invoke('save_data', { data });
  }

  // ---------- 冲突检查（JS 实现，与 Rust 逻辑一致） ----------
  function slotKey(wd, period) { return wd + '|' + period; }

  // 检查一组带老师标签的课程内部冲突
  function checkCourses(courses, date) {
    const conflicts = [];
    const bySlot = {};
    courses.forEach(sc => {
      const k = slotKey(sc.course.weekday, sc.course.period);
      (bySlot[k] = bySlot[k] || []).push(sc);
    });
    Object.entries(bySlot).forEach(([k, group]) => {
      if (group.length < 2) return;
      const [wd, period] = k.split('|').map(Number);

      // 老师撞课
      const teacherMap = {};
      group.forEach(sc => { (teacherMap[sc.teacher] = teacherMap[sc.teacher] || []).push(sc); });
      Object.entries(teacherMap).forEach(([teacher, tcs]) => {
        if (tcs.length >= 2) {
          tcs.forEach(tc => conflicts.push({
            kind: 'teacher_overlap', date, weekday: wd, period, teacher,
            class: tc.course.class,
            message: `老师撞课：${teacher} 在星期${wdCn(wd)}第${period + 1}节同时安排于多个班级`,
          }));
        }
      });

      // 班级撞课
      const classMap = {};
      group.forEach(sc => { (classMap[sc.course.class] = classMap[sc.course.class] || []).push(sc); });
      Object.entries(classMap).forEach(([cls, ccs]) => {
        if (ccs.length >= 2) {
          ccs.forEach(cc => conflicts.push({
            kind: 'class_overlap', date, weekday: wd, period,
            teacher: cc.teacher, class: cls,
            message: `班级撞课：${cls} 在星期${wdCn(wd)}第${period + 1}节被安排了多门课`,
          }));
        }
      });
    });
    return conflicts;
  }

  function wdCn(wd) { return ['一', '二', '三', '四', '五'][wd - 1] || '?'; }

  // 应用调整后某日期的课程
  function dayCourses(data, dateStr) {
    const d = new Date(dateStr + 'T00:00:00');
    const wd = d.getDay() === 0 ? 7 : d.getDay(); // 1=周一
    if (wd > 5) return [];
    let courses = data.courses.filter(c => c.weekday === wd).map(c => ({ ...c }));

    (data.adjustments || []).forEach(adj => {
      if (adj.date !== dateStr || adj.status === 'revoked') return;
      if (adj.kind === 'swap' && adj.from) {
        courses = courses.filter(c => !(c.weekday === adj.from.weekday && c.period === adj.from.period && c.class === adj.from.class));
        courses.push({ ...adj.to });
      } else if (adj.kind === 'extra') {
        courses.push({ ...adj.to });
      } else if (adj.kind === 'cancel' && adj.from) {
        courses = courses.filter(c => !(c.weekday === adj.from.weekday && c.period === adj.from.period && c.class === adj.from.class));
      }
    });
    return courses.map(c => ({ teacher: '我', course: c }));
  }

  function checkDayConflicts(data, dateStr) {
    return checkCourses(dayCourses(data, dateStr), dateStr);
  }

  // 把一条调整应用到课程列表（与 Rust apply_adjustment 一致）
  function applyAdjToCourses(courses, adj, same) {
    if (adj.kind === 'swap') {
      if (adj.from) courses = courses.filter(c => !same(c, adj.from));
      courses.push({ ...adj.to });
    } else if (adj.kind === 'extra') {
      courses.push({ ...adj.to });
    } else if (adj.kind === 'cancel' && adj.from) {
      courses = courses.filter(c => !same(c, adj.from));
    }
    return courses;
  }

  function checkAdjustment(data, adj) {
    const clone = structuredClone(data);
    clone.adjustments = (clone.adjustments || []).filter(a => a.id !== adj.id);
    clone.adjustments.push(adj);
    let conflicts = checkDayConflicts(clone, adj.date);

    // 对照教师课表：应用对方当天调整 + 本次互换镜像，避免把对方让出的课误报为冲突
    const d = new Date(adj.date + 'T00:00:00');
    const wd = d.getDay() === 0 ? 7 : d.getDay();
    if (wd <= 5) {
      const same = (a, b) => a.weekday === b.weekday && a.period === b.period && a.class === b.class;
      (data.teachers || []).forEach(ts => {
        let effective = (ts.courses || []).filter(c => c.weekday === wd).map(c => ({ ...c }));
        // 对方当天的有效调整
        (ts.adjustments || []).forEach(a => {
          if (a.date !== adj.date || a.status === 'revoked') return;
          effective = applyAdjToCourses(effective, a, same);
        });
        // 本次互换：对方让出 to（从对方课表选的那节）、接手我的原课 from
        if (adj.kind === 'swap' && adj.other_teacher === ts.teacher) {
          effective = effective.filter(c => !same(c, adj.to));
          if (adj.from) effective.push({ ...adj.from });
        }
        effective.forEach(tc => {
          if (tc.period === adj.to.period && tc.class === adj.to.class) {
            conflicts.push({
              kind: 'class_overlap', date: adj.date, weekday: wd, period: tc.period,
              teacher: ts.teacher, class: tc.class,
              message: `班级撞课：${ts.teacher} 已在星期${wdCn(wd)}第${tc.period + 1}节为该班排课`,
            });
          }
        });
      });
    }
    return conflicts;
  }

  function checkTeacher(ts) {
    return checkCourses(ts.courses.map(c => ({ teacher: ts.teacher, course: c })), null);
  }

  function teachingWeek(term, dateStr) {
    const start = new Date(term.start_date + 'T00:00:00');
    const date = new Date(dateStr + 'T00:00:00');
    if (date < start) return 0;
    const monday = d => { const x = new Date(d); const off = (x.getDay() + 6) % 7; x.setDate(x.getDate() - off); x.setHours(0,0,0,0); return x; };
    const sm = monday(start), dm = monday(date);
    return Math.max(1, Math.floor((dm - sm) / (7*86400000)) + 1);
  }

  function downloadBackup(data) {
    const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `课表备份_${new Date().toISOString().slice(0,10)}.json`;
    a.click();
  }

  // 暴露到全局（供 index.html 使用）
  window.AppData = {
    IS_TAURI,
    invoke,
    DEFAULT_DATA,
    loadData,
    saveData,
    checkDayConflicts,
    checkAdjustment,
    checkTeacher,
    teachingWeek,
    getDayCourses: dayCourses,
    wdCn,
    // AI 识别：透传图片字节、MIME、AI 配置到后端命令
    recognizeSchedule: (imageBytes, mime, config) =>
      invoke('recognize_schedule', { imageBytes: Array.from(imageBytes), mime, config }),
    // 开机自动启动开关
    setAutostart: enabled => invoke('set_autostart', { enabled }),
    // 选择备份目录（返回 null 表示取消或浏览器降级）
    pickBackupDir: () => invoke('pick_backup_dir'),
  };
})();
