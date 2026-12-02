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
      "step1": "Buka Kehadiran, kemudian Rekod. Tapis mengikut pekerja dan tarikh.",
      "step2": "Pilih $t(attendance.records.editRecord) pada rekod, buat pembetulan dan masukkan sebabnya.",
      "step3": "Simpan perubahan dan semak waktu baharu dalam Rekod.",
      "recovery": "Jika pilihan Edit tiada, minta bantuan pengguna yang mempunyai kebenaran mengurus kehadiran."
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
    }
  },
  "newTab": "Dibuka dalam tab baharu."
};
