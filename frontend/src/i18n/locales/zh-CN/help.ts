export const help = {
  "title": "帮助中心",
  "search": "搜索帮助文章",
  "noResults": "没有匹配的文章。",
  "clear": "清除搜索",
  "unavailable": "文章不可用",
  "browse": "浏览帮助",
  "topics": {
    "account": "账户访问",
    "attendance": "考勤",
    "selfService": "员工自助服务",
    "approvals": "审批",
    "payroll": "薪资"
  },
  "articles": {
    "reset-password": {
      "title": "重置我的密码",
      "summary": "请求发送密码重置邮件。",
      "keywords": "密码，登录",
      "step1": "在登录页面选择“忘记密码？”。",
      "step2": "输入账户邮箱并提交表单。",
      "step3": "打开邮件中的链接并设置新密码。",
      "recovery": "如果没有收到邮件，检查垃圾邮件文件夹或联系公司管理员。"
    },
    "lost-second-factor": {
      "title": "无法使用双重验证时获取帮助",
      "summary": "恢复账户访问。",
      "keywords": "双重验证，验证器，手机丢失",
      "step1": "如果保存了恢复码，请在登录页面依次选择“$t(auth.moreOptions)”和“$t(auth.recoveryCode)”，然后输入账户邮箱和恢复码。",
      "step2": "如果无法使用验证码或恢复码登录，请联系公司管理员，由系统超级管理员重置双重验证。",
      "step3": "重置后重新登录，并在账户安全设置中设置双重验证。",
      "recovery": "仅提供账户邮箱，妥善保管密码和验证码。"
    },
    "check-in-and-out": {
      "title": "上下班打卡",
      "summary": "记录班次的开始和结束时间。",
      "keywords": "打卡，上班，下班，二维码",
      "step1": "根据公司启用的考勤方式，打开考勤页面或扫描工作场所提供的二维码。",
      "step2": "根据提示在上班和下班时打卡。",
      "step3": "打开“我的考勤”核对时间。",
      "recovery": "打卡失败时，请按屏幕提示操作或联系考勤管理员。"
    },
    "missed-check-out": {
      "title": "补救漏打下班卡",
      "summary": "找出未结束的考勤记录并申请更正。",
      "keywords": "漏打卡，跨夜班次",
      "step1": "在“我的考勤”中查看哪条记录没有下班时间。",
      "step2": "如果上班打卡距今不到 24 小时，请使用平常的考勤方式下班打卡。",
      "step3": "对于较早或需更正的记录，请向考勤管理员提供日期和实际下班时间。",
      "recovery": "如果是跨夜班次，请提供上班和下班日期。"
    },
    "find-payslip": {
      "title": "查找工资单",
      "summary": "查看或下载已发布的工资单。",
      "keywords": "工资，薪资，工资单，PDF 文件",
      "step1": "在员工门户中打开“我的工资单”。",
      "step2": "选择所需工资周期的工资单。",
      "step3": "选择“下载 PDF”保存副本。",
      "recovery": "如果没有显示所需周期，请向薪资团队确认工资单是否已发布。"
    },
    "request-leave": {
      "title": "申请请假并查看状态",
      "summary": "提交申请并跟踪审批结果。",
      "keywords": "假期余额，年假，待审批",
      "step1": "打开“请假”，查看所需假期类型的余额。",
      "step2": "选择“$t(portal.leave.apply)”，选择类型和日期并提交。",
      "step3": "在“$t(portal.leave.tabs.requests)”标签页查看状态。",
      "recovery": "如果无法提交申请或余额有误，请联系人力资源团队。"
    },
    "correct-attendance": {
      "title": "更正考勤记录",
      "summary": "更新时间并填写更正原因。",
      "keywords": "漏打卡，修改，下班",
      "step1": "打开“考勤”的“记录”标签页，按员工和日期筛选。",
      "step2": "在记录中选择“$t(attendance.records.editRecord)”，修改时间并填写更正原因。",
      "step3": "保存更正并在记录中核对时间。",
      "recovery": "若无法编辑，请联系有考勤管理权限的人员。"
    },
    "review-leave": {
      "title": "审核请假申请",
      "summary": "检查详情并记录审批决定。",
      "keywords": "批准，拒绝，待审批",
      "step1": "打开“$t(approvals.title)”，选择“$t(approvals.tabs.leave)”。",
      "step2": "选择待审批申请所在的行。在申请摘要中核对员工、假期类型和日期，并按需填写审核备注。",
      "step3": "在摘要中选择“$t(common.approve)”或“$t(common.reject)”，然后使用相应的状态筛选条件核对结果。",
      "recovery": "如果申请从待审批列表消失，请检查状态筛选条件。"
    },
    "preview-payroll": {
      "title": "预览薪资计算",
      "summary": "处理薪资前检查计算结果和诊断信息。",
      "keywords": "计算，检查，薪资组",
      "step1": "打开“$t(payroll.process.title)”，选择工资组、年份和月份。应用会填写发薪日期。",
      "step2": "选择“$t(payroll.process.reviewButton)”，查看计算结果、警告和阻止处理的问题。",
      "step3": "核对金额并解决阻止处理的问题。",
      "recovery": "如果无法继续，请查看诊断消息指出的前置条件。"
    },
    "blocked-payroll": {
      "title": "了解薪资处理受阻的原因",
      "summary": "找出处理薪资前需要解决的问题。",
      "keywords": "法定规则，期初余额，PCB 计算",
      "step1": "选择工资组、年份和月份，然后选择“$t(payroll.process.reviewButton)”并查看阻止处理的消息。",
      "step2": "请薪资团队检查缺少的已验证法定规则或未对账的期初余额。",
      "step3": "解决后重新运行预览，并查看警告。",
      "recovery": "如果自动 PCB 计算不可用，请向薪资负责人咨询经外部验证的薪资导入流程。"
    }
  },
  "newTab": "在新标签页中打开。"
};
