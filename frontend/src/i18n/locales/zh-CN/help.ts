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
      "step1": "打开“考勤”的“记录”标签页，按员工和日期筛选。更正自己的记录时，也可打开“$t(portal.myAttendance.title)”的“$t(portal.myAttendance.historyTitle)”。",
      "step2": "在记录中选择“$t(attendance.records.editRecord)”，修改时间并填写更正原因。",
      "step3": "保存更正并核对更新后的时间。",
      "recovery": "若无法编辑，请联系有考勤管理权限的人员。"
    },
    "import-roster": {
      "title": "导入 Excel 排班表",
      "summary": "用工作簿为一周设置员工班次，或开始每周重复的班次。",
      "keywords": "excel, 排班, 班次, 导入, flexi, 模板",
      "step1": "打开“$t(attendance.page.title)”，然后打开“$t(attendance.page.tabs.shifts)”。选择“$t(attendance.shifts.rosterImport.title)”。选择“$t(attendance.shifts.rosterImport.week_only)”或“$t(attendance.shifts.rosterImport.repeat_weekly)”。将“$t(attendance.shifts.rosterImport.weekOf)”或“$t(attendance.shifts.editor.effectiveFrom)”设为今天或以后，然后选择“$t(attendance.shifts.rosterImport.template)”。",
      "step2": "在 Employee roster 工作表上，为每个员工编号保留一行。在日期单元格中输入 Flexi、Off、Company、Shift settings 工作表中的班次名称，或 22:00-07:00 grace 10 这样的时间。单元格留空则保留该日当前班次。如果省略 grace，则为 15 分钟，且开始时间必须不同于结束时间。",
      "step3": "在 Shift settings 工作表上，复制 Example Night 并改名，或编辑已有模板 ID 的行。开始和结束小时从 1 到 24 中选择，24 表示午夜。Example Night 这一行不会被导入。模式为 work 时，宽限分钟为 0 到 120，grace 留空则使用 15。模式为 open 时，时间和 grace 都留空。不要更改内置的 Flexi、Off 和 Company 行。使用这些词作为新名称时，必须以“Shift: ”开头。",
      "step4": "上传 .xlsx 文件并选择“$t(attendance.shifts.bulk.review)”。核对每个人的拟定日期，以及任何“$t(attendance.shifts.rosterImport.settings)”。",
      "step5": "如果检查结果显示“$t(attendance.shifts.bulk.conflict)”，为该员工选择“$t(attendance.shifts.bulk.replace)”或“$t(attendance.shifts.bulk.exclude)”。然后选择“$t(attendance.shifts.rosterImport.confirm)”和“$t(attendance.shifts.rosterImport.publishChanges)”。",
      "step6": "打开导入的那一周并核对班次。选择“$t(attendance.shifts.rosterImport.week_only)”会应用该工作簿中从今天起的日期。选择“$t(attendance.shifts.rosterImport.repeat_weekly)”从你选择的日期开始，更早的周保持不变。",
      "recovery": "文件必须是下载的 .xlsx 模板，而且该周不能全部位于过去。无法识别的员工编号或班次名称会阻止检查。如果检查期间排班发生变化，请选择“$t(attendance.shifts.bulk.refresh)”，并在发布前再次预览工作簿。"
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
    },
    "opening-balances": {
      "title": "导入并核对年初至今（YTD）期初余额",
      "summary": "通过 12 项控制总额核验迁移 1 月至 11 月累计薪资数据。",
      "keywords": "YTD，期初余额，数据迁移，TP3，CP38，对账",
      "step1": "打开“$t(payroll.openingBalances.title)”，选择纳税年份，然后点击“$t(payroll.openingBalances.importButton)”。",
      "step2": "上传 CSV 或 JSON 文件并在导入草稿批次前核对全部 12 项控制总额。",
      "step3": "由第二位薪资审核人核对金额并点击“$t(payroll.openingBalances.reconcileAction)”，启用引擎累计数据。",
      "recovery": "对账强制执行四眼复核控制：导入草稿批次的用户不能由同一人执行对账。"
    },
    "statutory-governance": {
      "title": "管理与核验法定税率规则集",
      "summary": "维护 EPF、SOCSO、EIS、LINDUNG 24 JAM 与 PCB 的生效日期税率表及 2027 年就绪状态。",
      "keywords": "法定规则，EPF，SOCSO，EIS，PCB，SHA-256，2027",
      "step1": "打开“$t(platformAdmin.statutory.title)”，查看当年和次年的法定规则覆盖就绪卡片。",
      "step2": "从现有税率表克隆生成未来生效日期的草案规则集并检查各级距参数。",
      "step3": "填写 HTTPS 官方来源链接、版本标识、64 位 SHA-256 校验和及密码二次验证以完成核验。",
      "recovery": "已停用的规则集将保留用于历史审计，但不会覆盖新的工资期间。"
    },
    "attendance-payroll-staging": {
      "title": "从考勤缺勤暂存工资扣款",
      "summary": "将无故缺勤天数快速转为发薪前的草稿工资扣款调整条目。",
      "keywords": "缺勤，考勤，无薪假，工资扣款，暂存",
      "step1": "打开“$t(payroll.process.title)”，选择发薪年份和月份，并在调整卡片点击“$t(payroll.process.stageFromAttendance)”。",
      "step2": "核对列出的员工、缺勤日期（已自动排除已批准假期）以及按日折算扣款额。",
      "step3": "勾选需暂存的员工并确认，随后即可在工资预览中查看已生成的扣款项。",
      "recovery": "该发薪周期内已暂存过考勤扣款的员工会自动跳过，防止重复扣款。"
    },
    "offboarding-settlement": {
      "title": "计算最终结算与暂存年假折现",
      "summary": "预览按比例计发的末月工资、1955 年劳工法令年假折现与 CP22A 申报就绪状态。",
      "keywords": "离职，最终结算，年假折现，ORP，CP22A",
      "step1": "在员工档案保存离职日期，或在“$t(employees.offboarding.title)”面板中输入假设离职日期。",
      "step2": "查看按日历天数折算的末月工资、按基本工资除以 26 计发的未休年假折现及离职检查清单。",
      "step3": "确认已保存最终离职日期后，点击“$t(employees.offboarding.stageEncashment)”将应税折现写入末月发薪周期。",
      "recovery": "请先在员工档案保存离职日期，然后再暂存年假折现或生成 CP22A 表格。"
    },
    "merit-late-assist": {
      "title": "查看迟到扣分建议与导出功绩表",
      "summary": "导出月度功绩 CSV 汇总表并根据考勤迟到记录按分钟快速记入扣分。",
      "keywords": "功绩，惩戒，迟到，CSV 导出，按分钟",
      "step1": "在“$t(merit.title)”选择目标月份并点击“$t(merit.lateAssistButton)”。",
      "step2": "核对考勤标记为迟到的员工、依据班次计算的迟到分钟数及建议扣分。",
      "step3": "点击未记录条目的“$t(merit.recordLate)”按钮即可入账，或点击“$t(merit.exportCsv)”下载当月汇总 CSV。",
      "recovery": "若部门尚未配置按分钟扣分项目，请先加载酒店模板或新增按分钟迟到项目。"
    },
    "off-cycle-payroll": {
      "title": "运行非周期、奖金或离职结算发薪",
      "summary": "在同一月份内处理多批次发薪，且不会覆盖已有的常规周期发薪。",
      "keywords": "非周期发薪，奖金，佣金，离职结算，多批次发薪",
      "step1": "打开“$t(payroll.process.title)”，选择薪资组、年份和月份，并在“$t(payroll.process.runTypeLabel)”下选择非周期发薪类型。",
      "step2": "可在“$t(payroll.process.employeeFilterLabel)”下按需勾选特定在职员工，然后点击“$t(payroll.process.reviewButton)”。",
      "step3": "核对计算总额与法定扣除后提交草稿，系统将为该批次分配独立的发薪序号。",
      "recovery": "每组每月的常规发薪仅允许存在一条有效批次；如需追加发薪，请切换为奖金、佣金、非周期或离职结算。"
    },
    "multi-level-approvals": {
      "title": "配置多级审批规则、代理委托与资料变更审核",
      "summary": "管理按汇报层级路由的两级审批、外出代理委托、薪资变更审核及员工自助资料修改。",
      "keywords": "审批，汇报层级，代理委托，两级审批，调薪审核，资料变更",
      "step1": "打开“$t(approvals.title)”，使用“我的团队”或“全公司”范围切换筛选直属下属或公司全部申请。",
      "step2": "审核待处理的请假、报销、加班、“$t(approvals.tabs.salary_changes)”和“$t(approvals.tabs.profile_changes)”，并确保二级审批人与一级审批人不同。",
      "step3": "切换到“$t(approvals.tabs.governance)”标签页，添加按金额/天数触发的两级审批规则或设置外出审批代理。",
      "recovery": "若二级审批需要更高角色或不同的审批人复核，请通知具有权限的经理或人事审批人完成终审。"
    },
    "shift-swaps-and-breaks": {
      "title": "记录考勤休息时段与发起换班申请",
      "summary": "在当班期间记录午休、小憩或祈祷休息，并向同事发起班次互换。",
      "keywords": "休息打卡，换班，员工自助考勤，同事",
      "step1": "在“$t(portal.myAttendance.title)”完成上班打卡后，即可使用休息记录卡片。",
      "step2": "点击对应休息类型按钮开始休息，恢复工作时点击结束休息。",
      "step3": "在换班申请卡片中选择目标同事与日期提交申请；同事同意后将提交主管审批。",
      "recovery": "换班日期不能早于今天，且同一时间仅允许开启一条进行中的休息记录。"
    },
    "company-user-groups": {
      "title": "安全管理公司权限组",
      "summary": "在自身已有权限范围内创建并维护部门权限组。",
      "keywords": "用户组，权限分配，委托授权，角色权限",
      "step1": "从管理菜单进入“$t(nav.userGroups)”。",
      "step2": "创建新权限组，或编辑权限范围均包含在您当前权限之内的现有组。",
      "step3": "向权限组添加成员以授予累加的公司级权限，同时确保平台级敏感权限不会被越权授予。",
      "recovery": "包含超出您当前权限项的用户组仅支持只读查看；如需调整请联系超级管理员。"
    }
  },
  "newTab": "在新标签页中打开。"
};
