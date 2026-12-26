export const help = {
  "title": "說明中心",
  "search": "搜尋說明文章",
  "noResults": "沒有符合的文章。",
  "clear": "清除搜尋",
  "unavailable": "文章無法使用",
  "browse": "瀏覽說明",
  "topics": {
    "account": "帳戶存取",
    "attendance": "出勤",
    "selfService": "員工自助服務",
    "approvals": "審批",
    "payroll": "薪資"
  },
  "articles": {
    "reset-password": {
      "title": "重設我的密碼",
      "summary": "要求寄送密碼重設郵件。",
      "keywords": "密碼，登入",
      "step1": "在登入畫面選擇「忘記密碼？」。",
      "step2": "輸入帳戶電子郵件地址並送出表單。",
      "step3": "開啟郵件中的連結並設定新密碼。",
      "recovery": "若未收到郵件，請檢查垃圾郵件資料夾或聯絡公司管理員。"
    },
    "lost-second-factor": {
      "title": "無法使用雙重驗證時取得協助",
      "summary": "恢復帳戶存取。",
      "keywords": "雙重驗證，驗證器，手機遺失",
      "step1": "若已儲存復原碼，請在登入畫面依序選擇「$t(auth.moreOptions)」和「$t(auth.recoveryCode)」，再輸入帳戶電子郵件地址和復原碼。",
      "step2": "若無法使用驗證碼或復原碼登入，請聯絡公司管理員，由系統超級管理員重設雙重驗證。",
      "step3": "重設後重新登入，並在帳戶安全設定中設定雙重驗證。",
      "recovery": "僅提供帳戶電子郵件地址，妥善保管密碼和驗證碼。"
    },
    "check-in-and-out": {
      "title": "上下班打卡",
      "summary": "記錄班次的開始和結束時間。",
      "keywords": "打卡，上班，下班，QR 碼",
      "step1": "依公司啟用的出勤方式，開啟出勤頁面或掃描工作場所提供的 QR 碼。",
      "step2": "依畫面指示在上班和下班時打卡。",
      "step3": "開啟「我的出勤」核對時間。",
      "recovery": "若打卡失敗，請依畫面指示操作或聯絡出勤管理員。"
    },
    "missed-check-out": {
      "title": "處理漏打下班卡",
      "summary": "找出未結束的出勤記錄並申請更正。",
      "keywords": "漏打卡，跨夜班次",
      "step1": "在「我的出勤」查看哪筆記錄沒有下班時間。",
      "step2": "如果上班打卡距今不到 24 小時，請使用平常的出勤方式下班打卡。",
      "step3": "較早或需更正的記錄，請向出勤管理員提供日期與實際下班時間。",
      "recovery": "若屬跨夜班次，請提供上下班日期。"
    },
    "find-payslip": {
      "title": "尋找薪資單",
      "summary": "檢視或下載已發佈的薪資單。",
      "keywords": "工資，薪資，薪資單，PDF 檔案",
      "step1": "在員工入口網站開啟「我的薪資單」。",
      "step2": "選取所需薪資週期的薪資單。",
      "step3": "選擇「下載 PDF」以保存副本。",
      "recovery": "若未顯示所需週期，請向薪資團隊確認薪資單是否已發佈。"
    },
    "request-leave": {
      "title": "申請請假並查看狀態",
      "summary": "送出申請並追蹤審批結果。",
      "keywords": "假期餘額，年假，待審批",
      "step1": "開啟「請假」，查看所需假期類型的餘額。",
      "step2": "選擇「$t(portal.leave.apply)」，選取類型和日期並送出。",
      "step3": "在「$t(portal.leave.tabs.requests)」分頁查看狀態。",
      "recovery": "若無法送出申請或餘額有誤，請聯絡人力資源團隊。"
    },
    "correct-attendance": {
      "title": "更正出勤記錄",
      "summary": "更新時間並填寫更正原因。",
      "keywords": "漏打卡，修改，下班",
      "step1": "開啟「出勤」的「記錄」分頁，依員工和日期篩選。更正自己的記錄時，也可開啟「$t(portal.myAttendance.title)」的「$t(portal.myAttendance.historyTitle)」。",
      "step2": "在記錄中選擇「$t(attendance.records.editRecord)」，修改時間並填寫更正原因。",
      "step3": "儲存更正並核對更新後的時間。",
      "recovery": "若無法編輯，請聯絡具有出勤管理權限的人員。"
    },
    "import-roster": {
      "title": "匯入 Excel 排班表",
      "summary": "用工作簿為一週設定員工班次，或開始每週重複的班次。",
      "keywords": "excel, 排班, 班次, 匯入, flexi, 範本",
      "step1": "開啟「$t(attendance.page.title)」，然後開啟「$t(attendance.page.tabs.shifts)」。選擇「$t(attendance.shifts.rosterImport.title)」。選擇「$t(attendance.shifts.rosterImport.week_only)」或「$t(attendance.shifts.rosterImport.repeat_weekly)」。將「$t(attendance.shifts.rosterImport.weekOf)」或「$t(attendance.shifts.editor.effectiveFrom)」設為今天或以後，然後選擇「$t(attendance.shifts.rosterImport.template)」。",
      "step2": "在 Employee roster 工作表上，為每個員工編號保留一列。在日期儲存格中輸入 Flexi、Off、Company、Shift settings 工作表中的班次名稱，或 22:00-07:00 grace 10 這樣的時間。儲存格留空則保留該日目前班次。如果省略 grace，則為 15 分鐘，且開始時間必須不同於結束時間。",
      "step3": "在 Shift settings 工作表上，複製 Example Night 並改名，或編輯已有範本 ID 的列。開始和結束小時從 1 到 24 中選擇，24 表示午夜。Example Night 這一列不會被匯入。模式為 work 時，寬限分鐘為 0 到 120，grace 留空則使用 15。模式為 open 時，時間和 grace 都留空。不要更改內建的 Flexi、Off 和 Company 列。使用這些詞作為新名稱時，必須以「Shift: 」開頭。",
      "step4": "上傳 .xlsx 檔案並選擇「$t(attendance.shifts.bulk.review)」。核對每個人的擬定日期，以及任何「$t(attendance.shifts.rosterImport.settings)」。",
      "step5": "如果檢查結果顯示「$t(attendance.shifts.bulk.conflict)」，為該員工選擇「$t(attendance.shifts.bulk.replace)」或「$t(attendance.shifts.bulk.exclude)」。然後選擇「$t(attendance.shifts.rosterImport.confirm)」和「$t(attendance.shifts.rosterImport.publishChanges)」。",
      "step6": "開啟匯入的那一週並核對班次。選擇「$t(attendance.shifts.rosterImport.week_only)」會套用該工作簿中從今天起的日期。選擇「$t(attendance.shifts.rosterImport.repeat_weekly)」從你選擇的日期開始，更早的週保持不變。",
      "recovery": "檔案必須是下載的 .xlsx 範本，而且該週不能全部位於過去。無法識別的員工編號或班次名稱會阻止檢查。如果檢查期間排班發生變化，請選擇「$t(attendance.shifts.bulk.refresh)」，並在發布前再次預覽工作簿。"
    },
    "review-leave": {
      "title": "審核請假申請",
      "summary": "檢查詳情並記錄審批決定。",
      "keywords": "核准，拒絕，待審批",
      "step1": "開啟「$t(approvals.title)」，選擇「$t(approvals.tabs.leave)」。",
      "step2": "選取待審批申請所在的列。在申請摘要中核對員工、假期類型和日期，並視需要填寫審核備註。",
      "step3": "在摘要中選擇「$t(common.approve)」或「$t(common.reject)」，再使用對應的狀態篩選條件核對結果。",
      "recovery": "若申請從待審批清單消失，請檢查狀態篩選條件。"
    },
    "preview-payroll": {
      "title": "預覽薪資計算",
      "summary": "處理薪資前檢查計算結果與診斷訊息。",
      "keywords": "計算，檢查，薪資群組",
      "step1": "開啟「$t(payroll.process.title)」，選取薪資群組、年份和月份。應用程式會填入發薪日期。",
      "step2": "選擇「$t(payroll.process.reviewButton)」，查看計算結果、警告和阻止處理的問題。",
      "step3": "核對金額並解決阻止處理的問題。",
      "recovery": "如果無法繼續，請查看診斷訊息指出的先決條件。"
    },
    "blocked-payroll": {
      "title": "了解薪資處理受阻的原因",
      "summary": "找出處理薪資前需要解決的問題。",
      "keywords": "法定規則，期初餘額，PCB 計算",
      "step1": "選取薪資群組、年份和月份，再選擇「$t(payroll.process.reviewButton)」並查看阻止處理的訊息。",
      "step2": "請薪資團隊檢查缺少的已驗證法定規則或尚未對帳的期初餘額。",
      "step3": "解決後重新執行預覽，並查看警告。",
      "recovery": "若無法自動計算 PCB，請向薪資負責人詢問經外部驗證的薪資匯入流程。"
    },
    "opening-balances": {
      "title": "匯入與對帳年初至今（YTD）期初餘額",
      "summary": "透過 12 項控制總額核驗遷移 1 月至 11 月累計薪資資料。",
      "keywords": "YTD，期初餘額，資料遷移，TP3，CP38，對帳",
      "step1": "開啟「$t(payroll.openingBalances.title)」，選取課稅年度，然後點擊「$t(payroll.openingBalances.importButton)」。",
      "step2": "上傳 CSV 或 JSON 檔案並在匯入草稿批次前核對全部 12 項控制總額。",
      "step3": "由第二位薪資審核人核對金額並點擊「$t(payroll.openingBalances.reconcileAction)」，啟用引擎累計資料。",
      "recovery": "對帳強制執行四眼複核控制：匯入草稿批次的使用者不能由同一人執行對帳。"
    },
    "statutory-governance": {
      "title": "管理與驗證法定稅率規則集",
      "summary": "維護 EPF、SOCSO、EIS、LINDUNG 24 JAM 與 PCB 的生效日期稅率表及 2027 年就緒狀態。",
      "keywords": "法定規則，EPF，SOCSO，EIS，PCB，SHA-256，2027",
      "step1": "開啟「$t(platformAdmin.statutory.title)」，檢視當年度與次年度的法定規則涵蓋就緒卡片。",
      "step2": "從現有稅率表複製產生未來生效日期的草案規則集並檢查各級距參數。",
      "step3": "填寫 HTTPS 官方來源連結、版本標示、64 位元 SHA-256 校驗碼及密碼二次驗證以完成核驗。",
      "recovery": "已停用的規則集將保留用於歷史稽核，但不會涵蓋新的薪資期間。"
    },
    "attendance-payroll-staging": {
      "title": "從考勤缺勤暫存薪資扣款",
      "summary": "將無故缺勤天數快速轉為發薪前的草稿薪資扣款調整項目。",
      "keywords": "缺勤，考勤，無薪假，薪資扣款，暫存",
      "step1": "開啟「$t(payroll.process.title)」，選取發薪年份和月份，並在調整卡片點擊「$t(payroll.process.stageFromAttendance)」。",
      "step2": "核對列出的員工、缺勤日期（已自動排除已核准假別）以及按日折算扣款額。",
      "step3": "勾選需暫存的員工並確認，隨後即可在薪資預覽中查看已產生的扣款項目。",
      "recovery": "該發薪期間內已暫存過考勤扣款的員工會自動跳過，防止重複扣款。"
    },
    "offboarding-settlement": {
      "title": "計算最終結算與暫存年假折現",
      "summary": "預覽按比例計發的末月薪資、1955 年勞工法令年假折現與 CP22A 申報就緒狀態。",
      "keywords": "離職，最終結算，年假折現，ORP，CP22A",
      "step1": "在員工檔案儲存離職日期，或在「$t(employees.offboarding.title)」面板中輸入假設離職日期。",
      "step2": "檢視按日曆天數折算的末月薪資、依基本薪資除以 26 計發的未休年假折現及離職檢查清單。",
      "step3": "確認已儲存最終離職日期後，點擊「$t(employees.offboarding.stageEncashment)」將應稅折現寫入末月發薪期間。",
      "recovery": "請先於員工檔案儲存離職日期，然後再暫存年假折現或產生 CP22A 表格。"
    },
    "merit-late-assist": {
      "title": "檢視遲到扣分建議與匯出功績表",
      "summary": "匯出月度功績 CSV 彙總表並依據考勤遲到記錄按分鐘快速記入扣分。",
      "keywords": "功績，懲戒，遲到，CSV 匯出，按分鐘",
      "step1": "於「$t(merit.title)」選取目標月份並點擊「$t(merit.lateAssistButton)」。",
      "step2": "核對考勤標記為遲到的員工、依據班次計算的遲到分鐘數及建議扣分。",
      "step3": "點擊未記錄項目的「$t(merit.recordLate)」按鈕即可入帳，或點擊「$t(merit.exportCsv)」下載當月彙總 CSV。",
      "recovery": "若部門尚未設定按分鐘扣分項目，請先載入飯店範本或新增按分鐘遲到項目。"
    },
    "off-cycle-payroll": {
      "title": "執行非週期、獎金或離職結算發薪",
      "summary": "在同一月份內處理多批次發薪，且不會覆寫既有的常規週期發薪。",
      "keywords": "非週期發薪，獎金，佣金，離職結算，多批次發薪",
      "step1": "開啟「$t(payroll.process.title)」，選取薪資群組、年份與月份，並在「$t(payroll.process.runTypeLabel)」下選取非週期發薪類型。",
      "step2": "可依需要在「$t(payroll.process.employeeFilterLabel)」下勾選特定在職員工，再點擊「$t(payroll.process.reviewButton)」。",
      "step3": "核對計算總額與法定扣除後提交草稿，系統會為該批次指派獨立的發薪序號。",
      "recovery": "每組每月的常規發薪僅允許存在一筆有效批次；若需追加發薪，請切換為獎金、佣金、非週期或離職結算。"
    },
    "multi-level-approvals": {
      "title": "設定多級核准規則、代理委託與資料變更審核",
      "summary": "管理依彙報層級路由的兩級核准、外出代理委託、調薪審核及員工自助資料更新。",
      "keywords": "核准，彙報層級，代理委託，兩級核准，調薪審核，資料變更",
      "step1": "開啟「$t(approvals.title)」，使用「我的團隊」或「全公司」範圍切換篩選直屬下屬或公司全部申請。",
      "step2": "審核待處理的請假、報銷、加班、「$t(approvals.tabs.salary_changes)」與「$t(approvals.tabs.profile_changes)」，並確保第二級核准人與第一級不同。",
      "step3": "切換至「$t(approvals.tabs.governance)」分頁，新增依金額/天數觸發的兩級核准規則或設定外出核准代理。",
      "recovery": "若第二級核准需要更高角色或不同的審核人覆核，請通知具備權限的經理或人資核准人完成終審。"
    },
    "shift-swaps-and-breaks": {
      "title": "記錄出勤休息時段與發起換班申請",
      "summary": "在當班期間記錄午休、小憩或祈禱休息，並向同事發起班次互換。",
      "keywords": "休息打卡，換班，員工自助出勤，同事",
      "step1": "於「$t(portal.myAttendance.title)」完成上班打卡後，即可使用休息追蹤卡片。",
      "step2": "點擊對應休息類型按鈕開始休息，恢復工作時點擊結束休息。",
      "step3": "於換班申請卡片中選取目標同事與日期提交申請；同事接受後將送交主管核准。",
      "recovery": "換班日期不可早於今日，且同一時間僅允許存在一筆進行中的休息記錄。"
    },
    "company-user-groups": {
      "title": "安全管理公司權限群組",
      "summary": "在自身既有權限範圍內建立並維護部門權限群組。",
      "keywords": "使用者群組，權限指派，委託授權，角色權限",
      "step1": "從管理選單進入「$t(nav.userGroups)」。",
      "step2": "建立新權限群組，或編輯權限範圍皆包含於您目前權限之內的現有群組。",
      "step3": "將成員加入群組以授予累加的公司級權限，同時確保平台級敏感權限不會被越權授予。",
      "recovery": "包含超出您目前權限項目的群組僅供唯讀檢視；如需調整請聯絡超級管理員。"
    }
  },
  "newTab": "在新分頁中開啟。"
};
