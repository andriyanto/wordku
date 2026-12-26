# Roadmap fitur Formula

Status: 22 Desember 2026. Fitur **Formula** membuat WordKu bisa menghitung rumus di dalam dokumen, seperti lembar kerja Mathcad. Rumus disisipkan lewat **Insert › Formula**, di samping Insert › Equation. Dokumen ini membagi pekerjaannya per tahap. Satu tahap biasanya satu pull request. Tiap tahap mencantumkan hasil, uji, dan syarat selesainya.

Status tahap: ✅ selesai · 🔄 sedang dikerjakan · ⏳ belum dimulai.

## Keputusan yang sudah diambil

| Hal | Keputusan |
|---|---|
| Tempat menghitung | Hanya di dalam kotak Formula. Equation biasa tidak pernah dihitung. |
| Bentuk | Formula berupa blok tersendiri di halaman seperti equation tampilan (display), bukan di tengah kalimat. Satu blok bisa berisi beberapa baris; tiap baris satu rumus. |
| Lokasi | Hanya di isi utama dokumen, termasuk di dalam tabel. Tidak di header, footer, kotak teks, maupun catatan kaki. |
| Keterhubungan | Semua blok Formula dalam satu berkas saling terhubung: variabel yang didefinisikan di satu blok bisa dipakai blok mana pun di bawahnya. |
| Menu | Tombol **Formula** di tab Insert, di samping Equation. Labelnya "Formula". |
| Cara menulis | `x := 5` untuk definisi, `y =` untuk menampilkan nilai, `A := 3·r² =` untuk keduanya. |
| Urutan | Dari atas ke bawah dokumen. Tiap rumus hanya melihat variabel di atasnya. |
| Pemicu hitung | **Enter** setelah selesai menulis rumus, atau **klik di luar blok**. Enter tidak keluar dari blok, melainkan membuat baris baru di dalam blok yang sama. Selama masih mengetik, tidak ada yang dihitung ulang. |
| Keluar dari blok | Enter pada baris kosong terakhir (Enter dua kali; baris kosong dibuang), panah ke bawah dari baris terakhir, atau klik di luar blok. |
| Space | Sama seperti di Equation: merapikan rumus yang diketik (`a/b` lalu Space menjadi pecahan, `\alpha` menjadi α). Spasi tidak ikut dihitung, dan Space bukan pemicu hitung. Spasi di antara dua nama (`a b`) bukan perkalian; baris itu ditandai merah dengan saran `a·b`. |
| Perataan | Rata kiri secara bawaan. Formula mengikuti perataan paragrafnya, jadi bisa diatur dengan tombol perataan di Home, lewat style paragraf, atau lewat Equation › Justification. |
| Latar blok | Selebar rumus terpanjang di blok. Saat kursor di dalam blok: sedikit lebih gelap pada halaman terang, sedikit lebih terang pada halaman gelap. Di luar blok: warna halaman. |
| Tab | Sama seperti di Equation: pindah ke kotak berikutnya di dalam struktur (pembilang ke penyebut, bilangan ke pangkat), Shift+Tab mundur. Tidak menyisipkan tab dan bukan pemicu hitung. |
| Panel Formula | Panel samping dengan dua tab: **Blocks** (daftar semua blok Formula di berkas) dan **Variables** (daftar variabel yang terpakai beserta keterangannya). Muncul otomatis saat kursor masuk blok Formula dan tertutup saat keluar; bisa juga dibuka tetap lewat menu View. |
| Hitung ulang | Saat dipicu, seluruh Formula di dokumen dihitung ulang dalam langkah undo yang sama. Membuka dokumen dan mengganti wilayah juga memicu. |
| Penanda | Garis coret di tengah baris: merah untuk rumus yang belum lengkap atau salah, jingga untuk rumus yang ambigu (peringatan). Penanda muncul setelah dipicu, tidak saat mengetik, dan tidak ikut tercetak. |
| Desimal | Mengikuti wilayah (region) yang dipilih di WordKu, atau wilayah sistem kalau belum dipilih. |
| Angka hasil | Paling banyak 3 angka di belakang koma, tanpa nol di ujung. Angka sangat besar atau kecil ditulis sebagai `1,5·10²⁰`. |
| Nama variabel | Huruf diikuti huruf/angka adalah satu nama (`ab` bukan a·b). Subskrip termasuk nama (`F₁`). |
| Di Microsoft Word | Tampil sebagai persamaan biasa dengan hasil terakhir. Hanya WordKu yang menghitung ulang. Penandanya bookmark tersembunyi `_WordKuFormula…`. |
| Satuan | Belum di rilis pertama. Nilai disimpan sebagai struct supaya satuan bisa ditambahkan. |

## Rilis pertama

### Tahap 1. Mesin hitung ✅ (PR #81)

- `crates/doc/src/math_calc.rs` membaca pohon persamaan, menghitung, lalu menulis hasil setelah `=`.
- Isi yang didukung: angka, variabel, `+ − · × / ÷`, pangkat, pecahan, akar, kurung, perkalian tanpa tanda (`2x`).
- Kesalahan dilaporkan sebagai nilai, tidak pernah panic. Hasil lama tetap dibiarkan bila terjadi kesalahan.
- Uji: 13 uji unit, termasuk 5.000 rumus acak.

### Tahap 2. Objek Formula dan tombolnya ✅ (PR #82)

- **Model dokumen:** equation yang ditandai sebagai Formula (`Math::formula`), tampil (display) dan sendirian di paragrafnya. Paragraf-paragraf Formula yang berurutan dalam satu wadah (isi utama atau sel tabel) adalah satu blok; tiap baris blok adalah satu paragraf.
- **Perintah:** `insert.formula` menyisipkan blok Formula kosong sebagai paragraf tersendiri di posisi kursor, seperti equation tampilan, lalu langsung masuk mode edit. Formula tidak bisa disisipkan atau dipindah ke tengah kalimat. Di header, footer, kotak teks dan catatan kaki tombolnya nonaktif. Perintah ini juga tersedia untuk CLI, MCP dan control channel, seperti perintah lain.
- **Ribbon:** tombol **Formula** di Insert › Symbols, di samping Equation, dengan ikon sendiri yang digambar di kode (`icons.rs`).
- **Pengetikan:** memakai editor persamaan yang sudah ada (pecahan, pangkat, akar). `:=` otomatis ditampilkan sebagai `≔`.
- **Baris dalam blok:** Enter membuat baris baru di dalam blok Formula, berupa paragraf Formula berikutnya. Tiap baris dihitung sebagai satu rumus.
- **Perataan:** Formula rata kiri secara bawaan dan mengikuti perataan paragrafnya (tombol Home, style paragraf). Equation › Justification pada Formula mengatur perataan paragrafnya. Equation biasa tetap memakai perataannya sendiri (`m:jc`). Saat disimpan (tahap 3), perataan ini juga ditulis sebagai `m:jc` supaya Word menampilkannya sama.
- **Latar blok:** selama kursor di dalam blok, seluruh blok diberi latar sedikit lebih gelap pada halaman terang dan sedikit lebih terang pada halaman gelap (View › Switch Modes). Di luar blok, latarnya kembali ke warna halaman. Latar ini tidak ikut tercetak.
- **Keluar dari blok:** Enter pada baris kosong terakhir (Enter dua kali, seperti keluar dari daftar bernomor di Word; baris kosong itu dibuang), panah ke bawah dari baris terakhir, atau klik di luar blok.
- **Katalog:** tidak masuk `catalog.rs`, karena katalog itu daftar fitur Word untuk mengukur kesetaraan, dan Formula bukan fitur Word.
- **Uji:** perintah menyisipkan Formula; kotak Formula bisa diedit seperti equation; `hostile_params_never_panic` tetap hijau.
- **Selesai bila:** Formula bisa disisipkan dan diketik, tapi belum dihitung.

### Tahap 3. Simpan dan buka ✅ (PR #83)

- **DOCX:** Formula disimpan sebagai persamaan Word biasa (`m:oMathPara`) yang diapit bookmark tersembunyi `_WarkahFormula1`, `_WarkahFormula2` (`_WordKuFormula…` di berkas buatan WordKu, yang tetap dibaca), dan seterusnya. Perataannya ditulis sebagai `m:jc`, jadi Word menampilkannya sama.
  - **Kenapa bukan content control:** rencana awalnya content control (`w:sdt`). Bookmark dipilih karena persamaannya tetap berada di tempat yang dibaca semua aplikasi. Word menyimpan bookmark tersembunyi (yang namanya diawali `_`), dan aplikasi yang membuang bookmark hanya kehilangan tandanya, bukan persamaannya.
  - **Saat dibaca:** bookmark penanda dibuang dari dokumen dan tidak muncul di daftar bookmark. Penanda yang berdiri di luar paragraf atau di sekitar equation inline diabaikan.
- **Format lain:** ODT, RTF, HTML dan PDF menulis persamaan beserta isinya; penandanya hanya ada di DOCX.
- **Salin-tempel:** di WordKu yang sama, Formula tetap Formula. Ke WordKu lain, salinan yang berisi Formula ikut dibawa sebagai dokumen utuh, lewat jalur yang sama dengan gambar dan bentuk (PR #75).
- **Formula yang ditempel ke header, footer, kotak teks atau catatan kaki** berlaku sebagai equation biasa di sana.
- **Uji:** simpan lalu buka kembali tetap Formula dan bloknya utuh; file yang disimpan ulang Word (bookmark bernomor lain) tetap dikenali; bookmark lain tetap bookmark; tanpa penanda tetap equation biasa; salin ke WordKu lain tetap Formula.
- **Belum diuji dengan Microsoft Word sungguhan,** karena di lingkungan ini tidak ada Word. LibreOffice di sini juga tidak punya modul Math, jadi tidak bisa membuka persamaan apa pun.

### Tahap 4. Hitung ulang otomatis ✅ (PR #84)

- **Urutan dokumen:** isi utama, termasuk tabel, dibaca dari atas ke bawah. Header, footer, kotak teks dan catatan kaki tidak memuat Formula. Formula yang masuk ke sana, misalnya lewat tempel, diperlakukan sebagai equation biasa.
- **Kapan:** saat Enter ditekan di dalam blok Formula, saat kursor keluar dari blok, saat dokumen dibuka, dan saat wilayah diganti. Menghapus, menempel atau memindah blok Formula di luar mode edit juga memicu. Hasil hanya ditulis bila berubah, supaya tata letak tidak dihitung ulang tanpa perlu.
- **Undo:** pembaruan hasil masuk ke langkah undo yang sama dengan perubahan yang memicunya.
- **Desimal:** diambil dari `Session::region()`. Hitung ulang juga berjalan bila wilayah diganti. Koma desimal di persamaan saat ini tampil dengan spasi sesudahnya (`2, 5`), karena tata letak persamaan memperlakukan koma sebagai tanda baca; di Formula koma desimal harus tampil rapat (`2,5`).
- **Batas:** jumlah Formula yang dihitung per dokumen dibatasi supaya dokumen yang sengaja dibuat aneh tidak membuat WordKu macet.
- **Undo:** setelah Enter, hasil masuk ke langkah undo Enter itu. Setelah keluar dari baris lewat klik di luar blok, Escape atau panah, hasil masuk ke langkah undo tersendiri bernama "Calculate Formulas", karena keluar dari baris itu sendiri bukan suntingan. Kalau tidak ada hasil yang berubah, tidak ada langkah undo. Undo dan Redo tidak menghitung ulang; mereka mengembalikan hasil bersama suntingannya.
- **Di luar editor:** perintah lain yang mengubah daftar Formula (menghapus, memotong, menempel) juga memicu hitung ulang. Mengetik di teks biasa tidak memicu.
- **Saat dibuka:** hasil ditulis tanpa menandai dokumen berubah, jadi tersimpan pada penyimpanan berikutnya.
- **Ganti wilayah:** angka yang ditulis dengan pemisah desimal lama menjadi kesalahan di bawah wilayah baru. Hasilnya tetap yang lama sampai rumus diperbaiki; tahap 5 akan menandainya merah.
- **Koma desimal** di Formula tampil rapat (`2,5`). Di equation biasa koma tetap tanda baca.
- **Uji:** mengubah `x := 5` menjadi `6` lalu Enter memperbarui semua hasil di bawahnya; selama masih mengetik tidak ada hasil yang berubah; satu Ctrl+Z mengembalikan keduanya; dokumen tanpa Formula tidak berubah sama sekali (byte per byte).
- **Selesai bila:** mengetik di Formula langsung memperbarui hasil di seluruh dokumen.

### Tahap 5. Tampilan kesalahan ✅ (PR #85)

- **Merah (kesalahan):** rumus belum lengkap atau susunannya salah, variabel belum didefinisikan, pembagian dengan nol, atau hasilnya bukan angka. Tampil sebagai garis coret merah di tengah baris itu.
- **Jingga (peringatan, garis coret jingga):**
  - nama yang juga bisa dibaca sebagai perkalian, misalnya `ab` ketika `ab`, `a` dan `b` semuanya terdefinisi; nama `ab` yang dipakai;
  - variabel yang didefinisikan ulang dengan nilai berbeda.
- **Saran perkalian:** kalau `ab` belum terdefinisi tapi `a` dan `b` ada, kesalahannya menyarankan `a·b`.
- **Kapan penanda muncul:** dihitung saat rumus dipicu (Enter, keluar baris, buka berkas, hapus atau tempel). Baris yang sedang disunting tidak ditandai, begitu juga baris yang isinya sudah berubah sejak terakhir dihitung, sampai dipicu lagi. Undo dan Redo memperbarui penandanya.
- **Keterangan:** arahkan tetikus ke baris yang ditandai untuk melihat keterangannya. Keterangan masih dalam bahasa Inggris, dan belum lewat i18n.
- **Hanya di layar:** penanda tidak ikut dicetak dan tidak masuk PDF.
- **Perintah `formula.info`:** memberi teks, nomor baris, dan masalah Formula di posisi kursor, untuk MCP dan agen.

### Tahap 5b. Fungsi matematika, kalkulus dan pemilih fungsi ✅

Diputuskan sebelum panel: mesin hitung dilengkapi dulu, lalu pengguna diberi cara memilih fungsinya.

- **Fungsi bawaan:** `exp`, `ln`, `log` (basis 10, atau `log(x; b)`), `√` dan akar ke-n, `sin cos tan cot sec csc`, `arcsin arccos arctan arccot` (juga `asin`, `atan2` dan sejenisnya; `arctan(y; x)` dua argumen), `sinh cosh tanh coth`, `arsinh arcosh artanh`, `abs` dan `|x|`, `round` (dengan atau tanpa jumlah desimal), `floor ceil trunc sign mod`, `min max` (berapa pun argumennya), `C(n; k)`, `P(n; k)` dan faktorial `n!`.
- **Konstanta** `π` dan `e`. Mendefinisikan ulang nama bawaan boleh, dengan penanda jingga.
- **Sudut:** bawaan derajat (`sin(30) = 0,5`). `rad` setelah sudut menghitungnya dalam radian, `°` dalam derajat.
- **Pemisah argumen:** `;` selalu; `,` juga bila desimalnya titik.
- **Fungsi buatan sendiri:** `f(x) := x² + 1` lalu `f(3) =`; beberapa parameter `M(q; L) := q·L²/8`. Badan fungsi hanya melihat parameternya dan variabel global. Fungsi yang memanggil dirinya sendiri berhenti dengan kesalahan, tidak hang.
- **Kalkulus:** integral tentu `∫_a^b f(x) dx` (Simpson adaptif), jumlah `∑_(i=1)^n` dan perkalian `∏_(k=1)^n` (paling banyak 100.000 suku), dan turunan `d/dx f(x)` di nilai `x` saat itu.
- **Batas kerja:** tiap rumus dibatasi jumlah langkah hitungnya, supaya integral di dalam jumlah tidak membuat WordKu macet.
- **Pemilih fungsi:** saat kursor di blok Formula, kotak **Functions** muncul otomatis di kanan baris yang sedang diedit. Kategori di kiri (Roots & Powers, Exponents & Logarithms, Trigonometry, Hyperbolic, Rounding & Values, Minimum & Maximum, Combinatorics, Constants & Angles, Calculus & Series, Your Functions), isinya di kanan. Arahkan tetikus untuk melihat contoh, klik untuk menyisipkan dengan kotak kosong yang tinggal diisi. **Your Functions** berisi fungsi yang didefinisikan di berkas. ✕ menyembunyikannya sampai kursor keluar blok.
- **Uji:** setiap fungsi, sudut, pemisah argumen, fungsi buatan sendiri, integral, jumlah, perkalian dan turunan; setiap isi pemilih bisa dihitung setelah kotaknya diisi; letak pemilih tetap di dalam layar.

### Tahap 6. Panel Formula ✅

- **Letak:** di kanan jendela, seperti panel Styles. Bisa dipindah atau dilepas seperti panel lain.
- **Dua tab:** **Blocks** dan **Variables**. Tab terakhir yang dipilih diingat selama WordKu terbuka.
- **Tab Blocks:** semua blok Formula dalam berkas, berurutan, dengan nama **Block n · p. m** (nomor urut dan halaman tempat blok dimulai). Baris-barisnya ditampilkan sebagai teks ringkas (`L := 6`, `M = 11.25`); baris yang salah berwarna merah, yang meragukan jingga, dengan keterangan saat tetikus diarahkan. Blok tempat kursor berada disorot. Klik baris atau blok untuk melompat dan mengeditnya.
- **Tab Variables:** semua variabel, urut nama, dengan kolom cari. Tiap variabel menampilkan nilainya (definisi terakhir), blok tempat definisinya (bila lebih dari satu, beserta nilainya masing-masing), dan berapa baris yang memakainya. Penanda jingga: **Not used**, **Used above its definition**, **Defined again with another value**. Klik untuk melompat ke definisi pertamanya. Variabel milik ∑ atau ∫ (`i`, `x` dalam `dx`) dan parameter fungsi tidak dihitung sebagai pemakaian.
- **Muncul otomatis** saat kursor masuk blok Formula dan **tertutup** saat keluar. ✕ menyembunyikannya sampai kursor keluar dari blok itu. **View › Show › Formula Pane** membuatnya tetap terbuka.
- **Perintah baru:** `view.formulaPane`, `formula.goto {"line": n}`.
- **Uji:** daftar blok dan variabel (nilai, definisi ulang, pemakaian di atas definisi, tidak dipakai), `formula.goto` menghitung baris yang ditinggalkan, panel buka dan tutup otomatis, ✕, dan View › Formula Pane; tampilan diperiksa dengan `ui_shot`.

### Tahap 6b. Satuan ✅

Diputuskan 20 Desember 2026, sebelum tahap 7, karena tahap 7 mengatur tampilan hasil yang sudah bersatuan.

- **Satuan dipilih dari popup, tidak diketik.** Kotak Functions mendapat dua tab, **Functions** dan **Units**, dengan kategori di kiri dan isinya di kanan. Ketik `6`, klik `m`, jadi `6 m`.
- **Satuan tegak, variabel miring.** Hanya teks tegak yang ada di daftar satuan dibaca sebagai satuan; `m` yang diketik tetap variabel. Di Word tampil sama (tegak dan miring).
- **Sistem satuan:** SI dan satuan teknis (kgf, tf, kgf/cm², tf·m). Tanpa imperial.
- **Kategori:** Length, Area/Volume, Section properties (mm³, mm⁴, cm⁴, m⁴), Mass, Force, Moment, Distributed load (kN/m, kN/m², kgf/m), Stress/Pressure (Pa, kPa, MPa, GPa, N/mm², kgf/cm²), Density/Unit weight (kg/m³, kN/m³), Time, Velocity, Acceleration, Angle (°, rad), Temperature (°C, K), Others (%, Hz, kW, kJ). Satuan gabungan yang sering dipakai tersedia langsung; yang lain dirangkai dengan `·` dan `/`.
- **Cek dimensi:** setiap satuan diturunkan ke dimensi dasar SI. Menjumlahkan satuan yang tidak cocok (`6 m + 2 kN`) adalah kesalahan (coret merah).
- **Satuan hasil dihitung otomatis** dari satuan di rumus:
  - perkalian dan pembagian menggabungkan satuan (`2 kN · 3 m = 6 kN·m`); satuan berdimensi sama saling coret (`12 kN·m / 4 m = 3 kN`, `kN·m/m³` → `kN/m²`; `6 m / 2 m = 3`);
  - penjumlahan dan pengurangan memakai satuan suku pertama (`6 m + 50 cm = 6,5 m`);
  - tidak diubah ke SI dasar dan tidak diganti nama lain (`kN/m²` tetap, bukan `kPa`).
- **Mengganti satuan hasil:** klik satuan pada hasil; popup Units hanya menampilkan satuan berdimensi sama, ditambah **Automatic** di atas. Pilihan tersimpan di rumus (dan DOCX); hasil dihitung ulang dalam satuan itu. Automatic mengembalikannya ke satuan otomatis.
- **Suhu:** °C dan K dengan selisih 273,15. `T₁ − T₂` adalah selisih suhu; suhu yang dikalikan dengan satuan lain dihitung sebagai selisih (pemuaian `α·ΔT·L`); menjumlahkan dua suhu mutlak (`30 °C + 20 °C`) diberi penanda jingga.
- **Tanpa satuan:** satuan tidak wajib. Angka tanpa satuan adalah angka biasa; rumus yang seluruhnya tanpa satuan dihitung seperti sebelumnya, dan dokumen lama tidak berubah. Mengalikan atau membagi dengan angka biasa boleh (`2 · 6 m = 12 m`, `6 m / 2 = 3 m`). Menjumlahkan atau mengurangkan angka bersatuan dengan angka tanpa satuan (`6 m + 2`) adalah kesalahan (coret merah, "2 tidak punya satuan"). `exp`, `ln` dan `log` hanya menerima angka tanpa satuan; `sin`, `cos` dan seterusnya angka tanpa satuan atau sudut; `√` membagi pangkat satuannya (`√(16 m²) = 4 m`).
- **Panel Formula:** nilai variabel ditampilkan dengan satuan definisinya; variabel tanpa satuan hanya nilainya, tanpa penanda.
- **Uji:** setiap kategori dan konversinya; aturan satuan hasil; satuan tidak cocok; satuan pilihan pengguna tersimpan dan dibuka kembali dari DOCX; suhu; `m` yang diketik tetap variabel; rumus tanpa satuan tetap sama; `6 m + 2` adalah kesalahan.
- **Yang dibuat:** `warkah_doc::math_units` (daftar satuan, dimensi, penggabungan dan penulisan), nilai rumus membawa satuannya (`math_calc::Value`), perintah `formula.insertUnit` dan `formula.resultUnit`, tab Units di popup dengan kategori **Result Unit** saat rumus menampilkan hasil bersatuan (terbuka sendiri saat kursor di hasil). Persen (`%`) adalah skala: `50 % · 8 = 4`, tetapi `ρ := 5 %` tetap ditampilkan `5 %`.

### Tahap 7. Pengaturan hasil ✅

- **Pengaturan dokumen** di panel Formula, tab baru **Settings**: jumlah desimal (bawaan 3, 0 sampai 15; nol di akhir dibuang), cara tampil angka besar (**Automatic**, **Scientific**, **Engineering**) dan **Group thousands** (bawaan menyala, pemisah ikut region: `1.234.567,5` atau `1,234,567.5`). Perintah `formula.settings`.
- **Per rumus** dari popup, tab baru **Result**: kategori **Decimals** (Document atau 0 sampai 15) dan **Notation** (Document, Automatic, Scientific, Engineering). Perintah `formula.format`; `null` kembali mengikuti dokumen.
- **Notasi:** Automatic menulis angka biasa dan memakai pangkat sepuluh hanya bila ≥ 10¹⁵ atau terlalu kecil untuk desimalnya; Scientific selalu `1,25·10⁴` (kecuali 1 sampai 10); Engineering pangkatnya kelipatan tiga (`12,5·10³`, `125·10⁻⁶`).
- **Disimpan di DOCX:** pengaturan dokumen sebagai properti dokumen `WarkahFormula` (`WordKuFormula` di berkas buatan WordKu, yang tetap dibaca) (File › Properties › Custom di Word); pengaturan per rumus di nama bookmark-nya (`_WordKuFormula4_D2_NE`). Content control tidak dipakai (lihat tahap 3).
- **Uji:** setiap notasi termasuk pembulatan yang naik pangkat, pemisah ribuan kedua region, pengaturan per rumus, pengaturan dokumen dan per rumus lewat perintah (termasuk Undo), simpan-buka DOCX.

### Tahap 8. Dokumentasi dan rilis 🔄

- ✅ Panduan pengguna bahasa Indonesia: *Panduan Fitur Formula* ([`docs/manual/Panduan_Formula_WordKu.docx`](manual/Panduan_Formula_WordKu.docx)), edisi 2 sejak 22 Desember 2026 dengan bab persamaan. Panduan bahasa Inggris belum.
- ✅ Nota teknis §26 sampai §34 mencatat setiap tahap.
- ✅ Versi 1.3.0 (fitur baru: Formula).
- ⏳ Diuji di Windows ARM64 (Adreno) lewat build CI, lalu rilis. Rilis dikerjakan pemilik repo.

## Setelah rilis pertama

Urutan ini bisa diubah sesuai kebutuhan.

1. **Rentang:** `i := 1..10` dan tabel nilai (fungsi bawaan, fungsi buatan sendiri dan `Σ` sudah ada di tahap 5b).
2. **Matriks dan vektor:** operasi dasar, transpose, determinan.
3. ✅ **Persamaan (solve block)**, 22 Desember 2026: menyelesaikan satu persamaan atau sistem persamaan. Lihat di bawah.
4. **Grafik** dari rumus, sebagai gambar di dokumen.
5. **Teks kondisi:** `if`, perbandingan (`<`, `≥`), dan cek desain seperti "OK" atau "Tidak OK".

### Persamaan ✅

- **Menulis:** `==` di Formula menjadi `⩵`, misalnya `Va − Vb ⩵ 0`. Baris itu menyatakan kedua sisinya sama; ia tidak mendefinisikan apa pun.
- **Menyelesaikan:** `Vb =` (atau rumus apa pun yang memakai `Vb`) dihitung dari persamaan di atasnya bila `Vb` belum didefinisikan dengan `:=`. Nilai yang dipakai adalah nilai variabel di baris yang meminta, jadi persamaan boleh ditulis sebelum `Va := 15`.
- **Sistem:** persamaan yang saling berbagi variabel diselesaikan bersama, misalnya ΣV dan ΣM untuk dua reaksi.
- **Satuan** variabel yang dicari disimpulkan dari persamaannya. `0` sendirian di satu sisi cocok dengan satuan apa pun.
- **Lebih dari satu jawaban:** dipakai yang positif terkecil (kalau tidak ada, yang terdekat ke nol) dan barisnya diberi peringatan jingga dengan jawaban lainnya. Persamaan lain bisa menentukan pilihannya.
- **Tidak bisa diselesaikan:** barisnya merah dengan alasannya: persamaan kurang (disebut variabel lain yang belum diketahui), saling bertentangan, atau tidak punya jawaban.
- **Batas:** perhitungannya numerik. Akar satu variabel dicari antara 10⁻⁹ dan 10¹² di kedua sisi nol; untuk sistem yang tidak linear, jawaban bisa terlewat. Paling banyak 1.000 persamaan per dokumen dan 100 variabel yang saling terhubung.
- **Belum ada:** nilai awal atau syarat (`x > 0`) dari pengguna.

## Aturan yang berlaku di semua tahap

- Tidak boleh panic: semua masukan dianggap tidak tepercaya, dan rekursi serta alokasi dibatasi.
- Clean room: perilaku dipelajari dari pengamatan dan spesifikasi publik, tanpa menyalin kode, aset atau teks dari Mathcad.
- Setiap tahap punya uji yang gagal tanpa perubahannya.
- Dokumen tanpa Formula tidak berubah sama sekali.
