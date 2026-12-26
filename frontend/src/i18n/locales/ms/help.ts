export const help = {
  "title": "Pusat bantuan",
  "search": "Cari artikel bantuan",
  "noResults": "Tiada artikel sepadan.",
  "clear": "Kosongkan carian",
  "unavailable": "Artikel tidak tersedia",
  "browse": "Layari bantuan",
  "topics": {
    "account": "Akses akaun",
    "attendance": "Kehadiran",
    "selfService": "Layan diri pekerja",
    "approvals": "Kelulusan",
    "payroll": "Gaji"
  },
  "articles": {
    "reset-password": {
      "title": "Tetapkan semula kata laluan saya",
      "summary": "Minta e-mel untuk menetapkan semula kata laluan.",
      "keywords": "kata laluan, log masuk",
      "step1": "Pada skrin log masuk, pilih Lupa kata laluan?",
      "step2": "Masukkan alamat e-mel akaun PayrollMY anda dan hantar borang.",
      "step3": "Buka pautan dalam e-mel dan tetapkan kata laluan baharu.",
      "recovery": "Semak folder spam. Jika e-mel masih belum diterima, minta pentadbir syarikat menyemak alamat e-mel akaun anda."
    },
    "lost-second-factor": {
      "title": "Bantuan apabila akses 2FA hilang",
      "summary": "Pulihkan akses apabila anda tidak dapat menjana kod pengesahan dua faktor.",
      "keywords": "2FA, pengesah, telefon hilang",
      "step1": "Jika anda menyimpan kod pemulihan, pilih “$t(auth.moreOptions)” dan kemudian “$t(auth.recoveryCode)” pada skrin log masuk. Masukkan e-mel akaun dan kod tersebut.",
      "step2": "Jika anda tidak dapat log masuk dengan kod, hubungi pentadbir syarikat untuk mengatur tetapan semula oleh pentadbir super sistem.",
      "step3": "Selepas tetapan semula, log masuk dan sediakan pengesahan dua faktor dalam tetapan keselamatan akaun.",
      "recovery": "Berikan alamat e-mel akaun kepada pihak sokongan. Rahsiakan kata laluan dan kod pengesahan."
    },
    "check-in-and-out": {
      "title": "Daftar masuk dan keluar kerja",
      "summary": "Rekod waktu mula dan tamat syif anda.",
      "keywords": "masuk kerja, keluar kerja, QR, Face ID",
      "step1": "Buka skrin kehadiran atau imbas kod QR di tempat kerja, mengikut kaedah yang diaktifkan oleh syarikat.",
      "step2": "Ikut arahan untuk daftar masuk apabila mula bekerja dan daftar keluar apabila tamat.",
      "step3": "Buka Kehadiran Saya dan semak masa yang direkodkan.",
      "recovery": "Jika daftar masuk ditolak, ikut arahan pada skrin atau hubungi pentadbir kehadiran."
    },
    "missed-check-out": {
      "title": "Terlupa daftar keluar kerja",
      "summary": "Cari rekod kehadiran yang masih terbuka dan dapatkan pembetulan.",
      "keywords": "terlupa, keluar, syif malam",
      "step1": "Buka Kehadiran Saya dan semak rekod yang tiada waktu keluar.",
      "step2": "Jika daftar masuk dibuat dalam tempoh 24 jam yang lalu, daftar keluar sekarang menggunakan kaedah biasa.",
      "step3": "Untuk rekod lebih lama atau waktu yang perlu dibetulkan, hubungi pentadbir kehadiran dan berikan tarikh serta waktu tamat sebenar.",
      "recovery": "Syif malam boleh tamat pada hari berikutnya. Berikan kedua-dua tarikh jika berlainan."
    },
    "find-payslip": {
      "title": "Cari slip gaji saya",
      "summary": "Lihat atau muat turun slip gaji yang telah diterbitkan.",
      "keywords": "gaji, slip, PDF",
      "step1": "Buka Slip Gaji Saya dalam portal pekerja.",
      "step2": "Pilih slip gaji untuk tempoh gaji yang diperlukan.",
      "step3": "Pilih Muat Turun PDF untuk menyimpan salinan.",
      "recovery": "Jika tempoh itu tiada, tanya pasukan gaji sama ada slip telah diterbitkan."
    },
    "request-leave": {
      "title": "Mohon cuti dan semak status",
      "summary": "Hantar permohonan cuti dan pantau keputusannya.",
      "keywords": "baki cuti, cuti tahunan, menunggu",
      "step1": "Buka Cuti dan semak baki bagi jenis cuti yang diperlukan.",
      "step2": "Pilih $t(portal.leave.apply), pilih jenis dan tarikh, kemudian hantar borang.",
      "step3": "Buka tab “$t(portal.leave.tabs.requests)” untuk melihat sama ada permohonan masih menunggu, diluluskan atau ditolak.",
      "recovery": "Jika permohonan tersekat atau baki kelihatan salah, hubungi HR sebelum memohon semula."
    },
    "correct-attendance": {
      "title": "Betulkan rekod kehadiran",
      "summary": "Kemas kini waktu yang direkodkan dan nyatakan sebabnya.",
      "keywords": "pembetulan, kehadiran, waktu keluar",
      "step1": "Buka Kehadiran, kemudian Rekod, dan tapis mengikut pekerja serta tarikh. Untuk membetulkan rekod sendiri, anda juga boleh membuka $t(portal.myAttendance.title) dan menggunakan $t(portal.myAttendance.historyTitle).",
      "step2": "Pilih $t(attendance.records.editRecord) pada rekod, buat pembetulan dan masukkan sebabnya.",
      "step3": "Simpan perubahan dan semak waktu yang dikemas kini.",
      "recovery": "Jika pilihan Edit tiada, minta bantuan pengguna yang mempunyai kebenaran mengurus kehadiran."
    },
    "import-roster": {
      "title": "Import jadual syif Excel",
      "summary": "Tetapkan syif kakitangan untuk satu minggu, atau mulakan corak mingguan, daripada buku kerja.",
      "keywords": "excel, jadual, syif, import, flexi, templat",
      "step1": "Buka $t(attendance.page.title), kemudian $t(attendance.page.tabs.shifts). Pilih $t(attendance.shifts.rosterImport.title). Pilih $t(attendance.shifts.rosterImport.week_only) atau $t(attendance.shifts.rosterImport.repeat_weekly). Tetapkan $t(attendance.shifts.rosterImport.weekOf) atau $t(attendance.shifts.editor.effectiveFrom) kepada hari ini atau kemudian, kemudian pilih $t(attendance.shifts.rosterImport.template).",
      "step2": "Pada helaian Employee roster, kekalkan satu baris bagi setiap nombor pekerja. Dalam sel hari, masukkan Flexi, Off, Company, nama syif daripada helaian Shift settings, atau waktu seperti 22:00-07:00 grace 10. Biarkan sel kosong untuk mengekalkan syif semasa hari itu. Jika grace ditinggalkan, nilainya 15 minit, dan waktu mula mesti berbeza daripada waktu tamat.",
      "step3": "Pada helaian Shift settings, salin Example Night dan namakan semula, atau edit baris yang sudah mempunyai ID templat. Pilih jam mula dan jam tamat dari 1 hingga 24; 24 ialah tengah malam. Baris Example Night tidak diimport. Untuk mod work, minit grace ialah dari 0 hingga 120, dan grace kosong bermaksud 15. Untuk mod open, biarkan waktu dan grace kosong. Jangan ubah baris terbina dalam Flexi, Off, dan Company. Nama baharu yang menggunakan salah satu perkataan itu mesti bermula dengan “Shift: ”.",
      "step4": "Muat naik fail .xlsx dan pilih $t(attendance.shifts.bulk.review). Semak hari yang dicadangkan bagi setiap orang dan sebarang $t(attendance.shifts.rosterImport.settings).",
      "step5": "Apabila semakan menunjukkan $t(attendance.shifts.bulk.conflict), pilih $t(attendance.shifts.bulk.replace) atau $t(attendance.shifts.bulk.exclude) untuk orang itu. Kemudian pilih $t(attendance.shifts.rosterImport.confirm) dan $t(attendance.shifts.rosterImport.publishChanges).",
      "step6": "Buka minggu yang diimport dan sahkan syif. Memilih $t(attendance.shifts.rosterImport.week_only) menggunakan tarikh dalam buku kerja itu bermula hari ini. Memilih $t(attendance.shifts.rosterImport.repeat_weekly) bermula pada tarikh yang anda pilih dan tidak mengubah minggu sebelumnya.",
      "recovery": "Fail mestilah templat .xlsx yang dimuat turun, dan minggu itu tidak boleh sepenuhnya pada masa lalu. Nombor pekerja atau nama syif yang tidak dikenali menghentikan semakan. Jika jadual berubah semasa anda menyemak, pilih $t(attendance.shifts.bulk.refresh) dan pratonton buku kerja sekali lagi sebelum menerbitkan."
    },
    "review-leave": {
      "title": "Semak permohonan cuti",
      "summary": "Semak butiran permohonan dan rekodkan keputusan.",
      "keywords": "lulus, tolak, cuti menunggu",
      "step1": "Buka $t(approvals.title) dan pilih $t(approvals.tabs.leave).",
      "step2": "Pilih baris permohonan yang menunggu. Dalam ringkasan, semak pekerja, jenis cuti dan tarikh, kemudian tambah catatan semakan jika perlu.",
      "step3": "Pilih $t(common.approve) atau $t(common.reject) dalam ringkasan. Sahkan keputusan menggunakan penapis status yang sepadan.",
      "recovery": "Semak penapis status jika permohonan hilang daripada senarai menunggu."
    },
    "preview-payroll": {
      "title": "Pratonton proses gaji",
      "summary": "Semak pengiraan dan diagnostik sebelum memproses gaji.",
      "keywords": "kira, semak, kumpulan gaji",
      "step1": "Buka $t(payroll.process.title) dan pilih kumpulan gaji, tahun dan bulan. Aplikasi mengisi tarikh bayaran.",
      "step2": "Pilih $t(payroll.process.reviewButton) untuk menyemak pengiraan, amaran dan halangan.",
      "step3": "Semak jumlah dan selesaikan halangan sebelum meneruskan proses.",
      "recovery": "Jika pratonton tersekat, semak mesej untuk mengenal pasti prasyarat yang perlu diselesaikan."
    },
    "blocked-payroll": {
      "title": "Fahami halangan proses gaji",
      "summary": "Kenal pasti perkara yang perlu diselesaikan sebelum memproses gaji.",
      "keywords": "peraturan berkanun, baki awal, PCB, MTD",
      "step1": "Pilih kumpulan gaji, tahun dan bulan. Kemudian pilih $t(payroll.process.reviewButton) dan baca mesej halangan.",
      "step2": "Kenal pasti prasyarat bagi setiap mesej. Peraturan berkanun yang belum disahkan atau baki awal yang belum diselaraskan perlu disemak oleh pasukan gaji.",
      "step3": "Jalankan semula pratonton setelah prasyarat dipenuhi. Semak amaran sebelum memproses gaji.",
      "recovery": "Jika PCB automatik tidak tersedia, tanya ketua pasukan gaji tentang import gaji yang disahkan secara luaran."
    },
    "opening-balances": {
      "title": "Import dan selaraskan baki awal YTD",
      "summary": "Pindahkan jumlah gaji dari Januari hingga November dengan semakan kawalan 12 medan.",
      "keywords": "YTD, baki awal, migrasi, TP3, CP38, penyelarasan",
      "step1": "Buka $t(payroll.openingBalances.title), pilih tahun taksiran dan pilih $t(payroll.openingBalances.importButton).",
      "step2": "Muat naik fail CSV atau JSON dan semak semua 12 jumlah kawalan sebelum mengimport kumpulan draf.",
      "step3": "Minta pelulus gaji kedua menyemak angka dan pilih $t(payroll.openingBalances.reconcileAction) supaya enjin mengaktifkan baki tersebut.",
      "recovery": "Penyelarasan menguatkuasakan kawalan empat mata: pengguna yang mengimport draf tidak boleh menyelaraskannya sendiri."
    },
    "statutory-governance": {
      "title": "Sediakan dan sahkan set peraturan statutori",
      "summary": "Urus jadual berkuat kuasa KWSP, PERKESO, EIS, LINDUNG 24 JAM dan PCB untuk kesediaan 2027.",
      "keywords": "peraturan statutori, KWSP, PERKESO, EIS, PCB, SHA-256, 2027",
      "step1": "Buka $t(platformAdmin.statutory.title) dan semak kad kesediaan liputan tahun semasa serta tahun hadapan.",
      "step2": "Klon jadual sedia ada menjadi set peraturan prototaip baharu bagi tarikh kuat kuasa akan datang dan semak julatnya.",
      "step3": "Sahkan prototaip menggunakan URL sumber HTTPS, versi sumber, cincangan SHA-256 64 aksara dan kata laluan pengesahan sebelum memproses gaji tempoh tersebut.",
      "recovery": "Set peraturan yang telah bersara kekal diarkibkan untuk audit sejarah dan tidak digunakan untuk tempoh gaji baharu."
    },
    "attendance-payroll-staging": {
      "title": "Sediakan potongan ketidakhadiran daripada kehadiran",
      "summary": "Tukarkan hari tidak hadir tanpa alasan kepada pelarasan potongan gaji draf.",
      "keywords": "tidak hadir, kehadiran, cuti tanpa gaji, potongan gaji, penyediaan",
      "step1": "Buka $t(payroll.process.title), pilih tahun dan bulan gaji, kemudian pilih $t(payroll.process.stageFromAttendance) di bahagian pelarasan.",
      "step2": "Semak senarai pekerja, tarikh tidak hadir (cuti diluluskan dikecualikan secara automatik) dan kadar potongan harian.",
      "step3": "Pilih pekerja yang ingin disediakan dan sahkan supaya setiap pekerja menerima kemasukan potongan draf sebelum pratonton gaji.",
      "recovery": "Pekerja yang sudah disediakan untuk tempoh tersebut akan dilangkau secara automatik untuk mengelakkan potongan berganda."
    },
    "offboarding-settlement": {
      "title": "Kira penyelesaian akhir dan sediakan tunai cuti",
      "summary": "Pratonton gaji akhir diprorata, tunai cuti tahunan Akta Kerja 1955 dan kesediaan Borang CP22A.",
      "keywords": "berhenti kerja, penamatan, gaji akhir, tunai cuti, ORP, CP22A",
      "step1": "Tetapkan tarikh berhenti kerja pada rekod pekerja atau masukkan tarikh simulasi dalam panel $t(employees.offboarding.title).",
      "step2": "Semak gaji diprorata, baki cuti tahunan dikira mengikut gaji pokok dibahagi 26 hari dan senarai semak penamatan.",
      "step3": "Setelah tarikh berhenti kerja disimpan, pilih $t(employees.offboarding.stageEncashment) untuk memasukkan tunai cuti bercukai ke tempoh gaji akhir.",
      "recovery": "Simpan tarikh berhenti kerja pada profil pekerja sebelum menyediakan kemasukan atau menjana Borang CP22A."
    },
    "merit-late-assist": {
      "title": "Semak kelewatan dan eksport markah merit",
      "summary": "Muat turun ringkasan CSV merit bulanan dan rekodkan potongan per minit daripada daftar masuk lewat.",
      "keywords": "merit, demerit, lewat, eksport CSV, per minit",
      "step1": "Buka $t(merit.title) bagi bulan sasaran dan pilih $t(merit.lateAssistButton).",
      "step2": "Semak pekerja yang daftar masuk lewat, kiraan minit kelewatan berbanding syif dan cadangan mata potongan per minit.",
      "step3": "Pilih $t(merit.recordLate) pada baris yang belum direkod untuk menyimpan potongan, atau pilih $t(merit.exportCsv) untuk memuat turun jadual ringkasan.",
      "recovery": "Jika tiada item per minit bagi jabatan tersebut, muatkan templat hotel lalai atau tambah item kelewatan per minit terlebih dahulu."
    },
    "off-cycle-payroll": {
      "title": "Jalankan gaji luar kitaran, bonus, atau penyelesaian akhir",
      "summary": "Proses beberapa larian gaji dalam bulan yang sama tanpa menimpa larian biasa sedia ada.",
      "keywords": "luar kitaran, bonus, komisen, penyelesaian akhir, pelbagai larian gaji",
      "step1": "Buka $t(payroll.process.title), pilih kumpulan gaji, tahun dan bulan, serta pilih jenis larian di bawah $t(payroll.process.runTypeLabel).",
      "step2": "Secara pilihan, pilih pekerja aktif tertentu di bawah $t(payroll.process.employeeFilterLabel) dan klik $t(payroll.process.reviewButton).",
      "step3": "Semak jumlah kiraan dan potongan berkanun, kemudian hantar draf supaya ia menerima nombor jujukan larian tersendiri.",
      "recovery": "Larian bulanan biasa hanya membenarkan satu larian aktif bagi setiap kumpulan dan tempoh; tukar kepada Bonus, Komisen, Luar Kitaran, atau Penyelesaian Akhir untuk larian tambahan."
    },
    "multi-level-approvals": {
      "title": "Konfigurasikan kelulusan berperingkat, perwakilan dan perubahan profil",
      "summary": "Urus kelulusan dua peringkat berhierarki, perwakilan luar pejabat, semakan perubahan gaji dan kemas kini profil pekerja.",
      "keywords": "kelulusan, hierarki, perwakilan, dua peringkat, perubahan gaji, kemas kini profil",
      "step1": "Buka $t(approvals.title) dan gunakan penapis Pasukan Saya atau Semua Syarikat untuk fokus kepada laporan langsung atau permohonan seluruh syarikat.",
      "step2": "Semak permohonan Cuti, Tuntutan, Kerja Lebih Masa, $t(approvals.tabs.salary_changes), dan $t(approvals.tabs.profile_changes), sambil memastikan pelulus Tahap 2 berbeza daripada Tahap 1.",
      "step3": "Buka tab $t(approvals.tabs.governance) untuk menambah peraturan ambang dua peringkat atau menjadualkan perwakilan kelulusan luar pejabat.",
      "recovery": "Jika kelulusan memerlukan peranan lebih tinggi di Tahap 2 atau penyemak berbeza daripada Tahap 1, serahkan kepada pengurus atau pelulus HR yang dibenarkan."
    },
    "shift-swaps-and-breaks": {
      "title": "Rekod rehat kehadiran dan mohon pertukaran syif",
      "summary": "Mulakan atau tamatkan rehat makan tengah hari, rehat biasa, atau solat semasa syif aktif dan cadangkan pertukaran syif dengan rakan sekerja.",
      "keywords": "rehat, pertukaran syif, kehadiran portal, rakan sekerja",
      "step1": "Daftar masuk syif anda di $t(portal.myAttendance.title) untuk membuka kad Penjejak Rehat.",
      "step2": "Gunakan butang jenis rehat untuk memulakan rehat dan pilih Tamat Rehat apabila menyambung kerja.",
      "step3": "Dalam kad Pertukaran Syif, pilih rakan sekerja dan tarikh sasaran untuk menghantar permohonan; selepas rakan sekerja menerima, pengurus akan meluluskannya.",
      "recovery": "Tarikh pertukaran syif tidak boleh pada masa lalu, dan hanya satu rehat aktif dibenarkan pada satu masa."
    },
    "company-user-groups": {
      "title": "Urus kumpulan kebenaran syarikat dengan selamat",
      "summary": "Wujudkan kumpulan kebenaran jabatan yang dihadkan oleh kebenaran anda sendiri.",
      "keywords": "kumpulan pengguna, kebenaran, perwakilan, akses peranan",
      "step1": "Buka $t(nav.userGroups) daripada menu pentadbiran.",
      "step2": "Wujudkan kumpulan baharu atau edit kumpulan sedia ada yang kebenarannya berada dalam skop akses anda sendiri.",
      "step3": "Tetapkan ahli ke kumpulan tersebut supaya mereka mendapat kebenaran tambahan peringkat syarikat tanpa mendedahkan kawalan seluruh platform.",
      "recovery": "Kumpulan yang mengandungi kebenaran melebihi peranan anda kekal baca sahaja; hubungi admin utama untuk mengubah suainya."
    }
  },
  "newTab": "Dibuka dalam tab baharu."
};
