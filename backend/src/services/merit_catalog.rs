//! The printed "Mata Merit & Demerit" sheet.
//!
//! The name stored on each row is the printed Malay wording, including its
//! printed spellings. The SPA shows that line from `merit.sheet.<template key>`
//! in the active language. The late row is marked "-" with no rate, so the
//! loaded default is one point per minute. A company can change that rate on
//! the item afterwards.

pub const LATE_GUIDANCE: &str = "Potongan markah dikira mengikut jumlah minit kelewatan";
pub const PER_MINUTE_DEFAULT: i32 = -1;

#[derive(Debug, Clone, Copy)]
pub struct SheetItem {
    pub key: &'static str,
    pub department: &'static str,
    pub polarity: &'static str,
    pub score_mode: &'static str,
    pub points: i32,
    pub name: &'static str,
    pub guidance: Option<&'static str>,
}

macro_rules! mark {
    ($key:literal, $dept:literal, merit, $pts:literal, $name:literal) => {
        SheetItem {
            key: $key,
            department: $dept,
            polarity: "merit",
            score_mode: "fixed",
            points: $pts,
            name: $name,
            guidance: None,
        }
    };
    ($key:literal, $dept:literal, demerit, $pts:literal, $name:literal) => {
        SheetItem {
            key: $key,
            department: $dept,
            polarity: "demerit",
            score_mode: "fixed",
            points: $pts,
            name: $name,
            guidance: None,
        }
    };
    ($key:literal, $dept:literal, late, $name:literal) => {
        SheetItem {
            key: $key,
            department: $dept,
            polarity: "demerit",
            score_mode: "per_minute",
            points: PER_MINUTE_DEFAULT,
            name: $name,
            guidance: Some(LATE_GUIDANCE),
        }
    };
}

pub const HOTEL_SHEET: &[SheetItem] = &[
    mark!(
        "hk.m.01",
        "Housekeeping",
        merit,
        2,
        "Membersihkan bilik dengan teliti dan sempurna"
    ),
    mark!(
        "hk.m.02",
        "Housekeeping",
        merit,
        2,
        "Menyusun Katil,batal dan cadar dengan kemas"
    ),
    mark!(
        "hk.m.03",
        "Housekeeping",
        merit,
        3,
        "Menghias bilik atau kawasan hotel sempena perayaan dengan kreatif tanpa perlu disuruh oleh Supervisor"
    ),
    mark!(
        "hk.m.04",
        "Housekeeping",
        merit,
        3,
        "Membuat dekorasi bilik yang cantik dan menarik"
    ),
    mark!(
        "hk.m.05",
        "Housekeeping",
        merit,
        2,
        "Menjaga kebersihan tandas dan lantai dengan baik"
    ),
    mark!(
        "hk.m.06",
        "Housekeeping",
        merit,
        2,
        "Memastikan bilik tidak berbau busuk"
    ),
    mark!(
        "hk.m.07",
        "Housekeeping",
        merit,
        2,
        "Memeriksa kemudahan bilik sebelum menyerahkan kepada receptionist"
    ),
    mark!(
        "hk.m.08",
        "Housekeeping",
        merit,
        2,
        "Melaporkan kerosakn bilik dengan segera"
    ),
    mark!(
        "hk.m.09",
        "Housekeeping",
        merit,
        1,
        "Menyiapkan kerja mengikut masa yang ditetapkan"
    ),
    mark!(
        "hk.m.10",
        "Housekeeping",
        merit,
        2,
        "Membantu rakan sekerja tanpa disuruh"
    ),
    mark!(
        "hk.m.11",
        "Housekeeping",
        merit,
        3,
        "Menerima pujian daripada pelanggan"
    ),
    mark!(
        "hk.m.12",
        "Housekeeping",
        merit,
        2,
        "Menunjukkan sikap rajin dan bertanggungjawab"
    ),
    mark!(
        "hk.m.13",
        "Housekeeping",
        merit,
        1,
        "Menjaga kebersihan stor dan peralatan"
    ),
    mark!(
        "hk.m.14",
        "Housekeeping",
        merit,
        2,
        "Memakai uniform yang bersih,kemas dan lengkap"
    ),
    mark!(
        "hk.m.15",
        "Housekeeping",
        merit,
        2,
        "Datang kerja tepat pada waktunya"
    ),
    mark!(
        "hk.m.16",
        "Housekeeping",
        merit,
        2,
        "Membantu menjaga kebersihan Kawasan umum hotel"
    ),
    mark!(
        "hk.m.17",
        "Housekeeping",
        merit,
        2,
        "Mengambil inisiatif sendiri tanpa menunggu arahan"
    ),
    mark!("hk.d.late", "Housekeeping", late, "Datang lewat bekerja"),
    mark!(
        "hk.d.01",
        "Housekeeping",
        demerit,
        -2,
        "Bilik tidak dibersihkan dengan sempurna"
    ),
    mark!(
        "hk.d.02",
        "Housekeeping",
        demerit,
        -3,
        "Cadar mempunyai Kesan darah tetapi tidak dibersihkan segera"
    ),
    mark!(
        "hk.d.03",
        "Housekeeping",
        demerit,
        -2,
        "Cadar berbulu,kotor atau tidak sesuai digunakan"
    ),
    mark!(
        "hk.d.04",
        "Housekeeping",
        demerit,
        -3,
        "Bilik mempunyai bau yang tidak menyenangkan"
    ),
    mark!(
        "hk.d.05",
        "Housekeeping",
        demerit,
        -2,
        "Air mop terlalu kotor atau berbau busuk"
    ),
    mark!(
        "hk.d.06",
        "Housekeeping",
        demerit,
        -2,
        "Lantai tidak dibersihkan dengan betul"
    ),
    mark!(
        "hk.d.07",
        "Housekeeping",
        demerit,
        -1,
        "Terlupa mengisi semula barang keperluan bilik"
    ),
    mark!(
        "hk.d.08",
        "Housekeeping",
        demerit,
        -2,
        "Kerja perlu dibuat semula kerana tidak kemas"
    ),
    mark!(
        "hk.d.09",
        "Housekeeping",
        demerit,
        -3,
        "Tidak melaporkan kerosakan bilik"
    ),
    mark!(
        "hk.d.10",
        "Housekeeping",
        demerit,
        -2,
        "Menggunakan telefon semasa waktu bekerja tanpa urusan kerja"
    ),
    mark!(
        "hk.d.11",
        "Housekeeping",
        demerit,
        -3,
        "Bersikap kasar terhadap pelanggan"
    ),
    mark!(
        "hk.d.12",
        "Housekeeping",
        demerit,
        -5,
        "Sengaja menyembunyikan kesalahan kerja"
    ),
    mark!(
        "hk.d.13",
        "Housekeeping",
        demerit,
        -2,
        "Tidak mengikat rambut semasa menjalankan kerja"
    ),
    mark!("hk.d.14", "Housekeeping", demerit, -2, "Datang lewat kerja"),
    mark!(
        "hk.d.15",
        "Housekeeping",
        demerit,
        -2,
        "Uniform kotor,tidak kemas atau tidak lengkap"
    ),
    mark!(
        "hk.d.16",
        "Housekeeping",
        demerit,
        -2,
        "Berbual terlalu lama sehingga mengganggu kerja"
    ),
    mark!(
        "hk.d.17",
        "Housekeeping",
        demerit,
        -2,
        "Tidak mengikut arahan Supervisor"
    ),
    mark!(
        "hk.d.18",
        "Housekeeping",
        demerit,
        -3,
        "Mengulangi kesalahan yang sama walaupun telah diberi teguran"
    ),
    mark!(
        "hk.d.19",
        "Housekeeping",
        demerit,
        -3,
        "Meninggalkan tempat kerja tanpa kebenaran"
    ),
    mark!(
        "rc.m.01",
        "Receptionist",
        merit,
        3,
        "Datang bekerja tepat pada waktunya"
    ),
    mark!(
        "rc.m.02",
        "Receptionist",
        merit,
        2,
        "Memakai uniform yang bersih,kemas dan lengkap"
    ),
    mark!(
        "rc.m.03",
        "Receptionist",
        merit,
        2,
        "Menyambut pelanggan dengan senyuman dan mesra"
    ),
    mark!(
        "rc.m.04",
        "Receptionist",
        merit,
        2,
        "Memberi layanan yang sopan dan professional"
    ),
    mark!(
        "rc.m.05",
        "Receptionist",
        merit,
        3,
        "Mendapat pujian daripada pelanggan"
    ),
    mark!(
        "rc.m.06",
        "Receptionist",
        merit,
        2,
        "Memastikan kaunter sentiasa bersih dan kemas"
    ),
    mark!(
        "rc.m.07",
        "Receptionist",
        merit,
        2,
        "Mengambil inisiatif sendiri tanpa menunggu arahan supervisor"
    ),
    mark!(
        "rc.m.08",
        "Receptionist",
        merit,
        2,
        "Membantu pelanggan menyelesaikan masalah dengan baik"
    ),
    mark!(
        "rc.m.09",
        "Receptionist",
        merit,
        2,
        "Menguruskan Check-In dan Check-Out dengan tepat"
    ),
    mark!(
        "rc.m.10",
        "Receptionist",
        merit,
        2,
        "Membuat serahan tugas (Hand Over) dengan lengkap"
    ),
    mark!(
        "rc.m.11",
        "Receptionist",
        merit,
        2,
        "Memastikan rekod tempahan dan pembayaran sentiasa teratur"
    ),
    mark!(
        "rc.m.12",
        "Receptionist",
        merit,
        2,
        "Membantu rakan sekerja apabila diperlukan"
    ),
    mark!(
        "rc.m.13",
        "Receptionist",
        merit,
        2,
        "Melaporkan masalah atau kerosakan kepada supervisor dengan segera"
    ),
    mark!(
        "rc.m.14",
        "Receptionist",
        merit,
        2,
        "Aktif membantu mempromosikan hotel dan boleh dipercayai"
    ),
    mark!(
        "rc.m.15",
        "Receptionist",
        merit,
        3,
        "Mengendalikan pelanggan yang cerewet dengan sabar"
    ),
    mark!(
        "rc.m.16",
        "Receptionist",
        merit,
        3,
        "Membantu meningkatkan jualan atau mendapatkan tempahan bilik"
    ),
    mark!("rc.d.late", "Receptionist", late, "Datang lewat bekerja"),
    mark!(
        "rc.d.01",
        "Receptionist",
        demerit,
        -2,
        "Uniform kotor,tidak kemas atau tidak lengkap"
    ),
    mark!(
        "rc.d.02",
        "Receptionist",
        demerit,
        -2,
        "Tidak menjaga kebersihan kaunter"
    ),
    mark!(
        "rc.d.03",
        "Receptionist",
        demerit,
        -2,
        "Tidak memberi senyuman atau layanan yang baik kepada pelanggan"
    ),
    mark!(
        "rc.d.04",
        "Receptionist",
        demerit,
        -1,
        "Tidak menjawab panggilan telefon Ketika bertugas tanpa sebab munasabah"
    ),
    mark!(
        "rc.d.05",
        "Receptionist",
        demerit,
        -3,
        "Tidak membuat serahan tugas dengan lengkap"
    ),
    mark!(
        "rc.d.06",
        "Receptionist",
        demerit,
        -2,
        "Tidak menyemak tempahan pelanggan dengan betul"
    ),
    mark!(
        "rc.d.07",
        "Receptionist",
        demerit,
        -2,
        "Kesilapan dalam pengiraan wang atau bayaran"
    ),
    mark!(
        "rc.d.08",
        "Receptionist",
        demerit,
        -2,
        "Tidak memasukkan maklumat pelanggan dengan betul"
    ),
    mark!(
        "rc.d.09",
        "Receptionist",
        demerit,
        -3,
        "Meninggalkan kaunter tanpa kebenaran atau pengganti"
    ),
    mark!(
        "rc.d.10",
        "Receptionist",
        demerit,
        -2,
        "Tidak melaporkan masalah kepada Supervisor"
    ),
    mark!(
        "rc.d.11",
        "Receptionist",
        demerit,
        -3,
        "Memberi maklumat yang salah kepada pelanggan kerana cuai"
    ),
    mark!(
        "rc.d.12",
        "Receptionist",
        demerit,
        -3,
        "Tidak mengikut arahan dan prosedur kerja"
    ),
    mark!(
        "rc.d.13",
        "Receptionist",
        demerit,
        -5,
        "Mendedahkan maklumat peribadi pelanggan"
    ),
    mark!(
        "rc.d.14",
        "Receptionist",
        demerit,
        -5,
        "Sengaja menyembunyikan kesilapan wang atau akaun"
    ),
    mark!(
        "rc.d.15",
        "Receptionist",
        demerit,
        -2,
        "Berbual terlalu lama sehingga mengabaikan tugas"
    ),
    mark!(
        "rc.d.16",
        "Receptionist",
        demerit,
        -2,
        "Tidak menyiapkan tugas dalam masa yang telah ditetapkan tanpa alasan yang munasabah"
    ),
    mark!(
        "rc.d.17",
        "Receptionist",
        demerit,
        -3,
        "Kesalahan yang sama berulang kali dilakukan walaupun telah diberi teguran atau pembetulan."
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotel_sheet_matches_the_printed_form() {
        assert_eq!(HOTEL_SHEET.len(), 71);
        let count = |dept, polarity| {
            HOTEL_SHEET
                .iter()
                .filter(|item| item.department == dept && item.polarity == polarity)
                .count()
        };
        assert_eq!(count("Housekeeping", "merit"), 17);
        assert_eq!(count("Housekeeping", "demerit"), 20);
        assert_eq!(count("Receptionist", "merit"), 16);
        assert_eq!(count("Receptionist", "demerit"), 18);

        let late: Vec<_> = HOTEL_SHEET
            .iter()
            .filter(|item| item.score_mode == "per_minute")
            .collect();
        assert_eq!(late.len(), 2);
        assert!(late.iter().all(|item| item.points == PER_MINUTE_DEFAULT));
        assert!(late.iter().all(|item| item.guidance == Some(LATE_GUIDANCE)));

        let keys: std::collections::HashSet<_> = HOTEL_SHEET.iter().map(|item| item.key).collect();
        assert_eq!(keys.len(), HOTEL_SHEET.len());
    }
}
