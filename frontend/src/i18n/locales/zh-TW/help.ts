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
      "step1": "開啟「出勤」的「記錄」分頁，依員工和日期篩選。",
      "step2": "在記錄中選擇「$t(attendance.records.editRecord)」，修改時間並填寫更正原因。",
      "step3": "儲存更正並在記錄中核對時間。",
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
    }
  },
  "newTab": "在新分頁中開啟。"
};
