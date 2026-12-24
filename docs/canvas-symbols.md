# Pustaka simbol Civil Engineering untuk Canvas

Status: 21 Desember 2026, usulan untuk ditinjau sebelum tahap 4 ([`canvas-roadmap.md`](canvas-roadmap.md)). Dokumen ini mendaftar simbol yang akan masuk kelompok **Civil Engineering** di tab Canvas: arti, bentuk, ukuran awal, titik acuan, parameter, dan label bawaannya. Simbol bertanda *(usulan)* belum ada di daftar yang disepakati dan menunggu keputusan pemilik repositori.

## Aturan umum

| Hal | Aturan |
|---|---|
| Asal gambar | Semua simbol digambar dalam kode oleh WordKu, dari konvensi umum gambar teknik dan buku analisis struktur, bukan disalin dari gambar, berkas, atau ikon produk lain (aturan *clean room*). Tidak ada berkas gambar yang ditambahkan ke repositori. |
| Bentuk di dokumen | Satu simbol adalah satu *freeform* (`a:custGeom`) di dalam canvas, sama seperti garis ukur. Geometrinya dibuat ulang dari bingkainya setiap kali anggota canvas berubah, jadi tanda kecil (arsiran, roda, kepala panah) tidak ikut melar saat simbol diperbesar. |
| Di DOCX | Ditulis sebagai freeform biasa bernama `Symbol <kode>`, misalnya `Symbol support.pin`. Word menggambarnya apa adanya. Saat dibaca kembali, WordKu mengenalinya sebagai simbol lagi. |
| Garis | Tebal 0,35 mm untuk garis simbol, 0,25 mm untuk arsiran, dan 0,7–0,9 mm untuk elemen struktur (balok, kolom). Warnanya hitam (#202020), atau warna garis shape bila diubah. |
| Isian | Kepala panah, titik buhul, tulangan, dan profil baja diisi warna garis. Bentuk lain tanpa isian. |
| Snap | Titik acuan simbol menempel ke titik snap. Untuk tumpuan, titik acuannya adalah titik buhul, supaya tumpuan jatuh tepat di ujung balok. |
| Label | Memakai label shape yang sudah ada (tahap 2). Tiap simbol punya letak label bawaan, misalnya `P` di atas beban terpusat. Label bisa diubah atau dikosongkan. |
| Arah | Simbol bisa diputar 90° dan dicerminkan, misalnya untuk jepit di kanan atau beban dari bawah. |

## A. Tumpuan

| Kode | Nama | Arti (kekangan dan reaksi) | Bentuk | Ukuran awal | Titik acuan | Parameter |
|---|---|---|---|---|---|---|
| `support.pin` | Sendi | Menahan geser arah x dan y, bebas berputar. Reaksi: Rx, Ry. | Segitiga sama kaki dengan puncak di titik buhul, lingkaran kecil di puncak, garis dasar dengan arsiran 45° di bawahnya. | Segitiga lebar 8 mm, tinggi 6 mm; arsiran 12 mm, jarak 2 mm. | Puncak segitiga | Putar 0/90/180/270° |
| `support.roller` | Rol | Menahan geser tegak lurus bidang tumpuan, bebas bergeser sejajar bidang dan berputar. Reaksi: Ry. | Segitiga di atas dua lingkaran (roda), garis dasar dengan arsiran di bawah roda. | Segitiga 8 × 5 mm, roda ⌀ 2,4 mm. | Puncak segitiga | Putar |
| `support.fixed` | Jepit | Menahan geser x, y, dan putaran. Reaksi: Rx, Ry, M. | Garis dinding tegak dengan arsiran 45° di sisi luarnya. | Dinding 14 mm, arsiran jarak 2 mm. | Tengah garis dinding | Putar / cermin (dinding kiri, kanan, atas, bawah) |
| `support.hinge` | Sendi dalam *(usulan)* | Sambungan sendi di dalam batang: momen nol di titik itu. | Lingkaran kosong di atas garis batang. | ⌀ 2,4 mm | Pusat lingkaran | — |
| `support.spring` | Pegas *(usulan)* | Tumpuan elastis (kekakuan k). | Garis zig-zag tegak, garis dasar dengan arsiran. | Tinggi 12 mm | Ujung atas | Putar |

## B. Elemen struktur

| Kode | Nama | Arti | Bentuk | Ukuran awal | Titik acuan | Parameter |
|---|---|---|---|---|---|---|
| `member.beam` | Balok | Batang lentur mendatar dalam model garis. | Garis tebal mendatar. | 40 mm, tebal 0,9 mm | Ujung kiri | Panjang (ditarik), tebal garis |
| `member.column` | Kolom | Batang tekan tegak dalam model garis. | Garis tebal tegak. | 30 mm, tebal 0,9 mm | Ujung bawah | Panjang |
| `member.truss` | Rangka batang | Rangka sendi (batang hanya menerima gaya aksial). | Batang tepi bawah dan atas, batang tegak dan diagonal; titik buhul berupa titik hitam. | 40 × 12 mm, 4 panel | Buhul kiri bawah | Jumlah panel (2–12), tinggi, tipe (Pratt, Howe, Warren) |

## C. Beban

| Kode | Nama | Arti | Bentuk | Ukuran awal | Titik acuan | Label bawaan |
|---|---|---|---|---|---|---|
| `load.point` | Beban terpusat | Gaya di satu titik. | Panah dengan kepala terisi menempel di titik kerja. | Panjang 12 mm, kepala 2,5 × 1,6 mm | Ujung kepala panah | `P` di sisi ekor |
| `load.uniform` | Beban merata | Beban sama besar sepanjang bentang. | Garis atas sejajar batang dan panah-panah berjarak sama ke batang. | Tinggi 8 mm, jarak panah 5 mm | Ujung kiri di batang | `q` di atas garis |
| `load.triangular` | Beban segitiga | Beban naik linier dari nol ke q. | Garis miring dari nol ke tinggi penuh, panah setinggi garis miring. | Tinggi maks. 12 mm | Ujung nol di batang | `q` di ujung tinggi |
| `load.trapezoidal` | Beban trapesium *(usulan)* | Beban linier dari q1 ke q2. | Seperti beban segitiga, dengan dua ketinggian ujung. | Tinggi 5 dan 12 mm | Ujung kiri di batang | `q1`, `q2` |
| `load.moment` | Momen | Momen terpusat. | Busur tiga perempat lingkaran dengan kepala panah di ujungnya, titik di pusat. | Jari-jari 6 mm | Pusat busur | `M`; arah searah atau berlawanan jarum jam |

## D. Arsiran

| Kode | Nama | Arti | Bentuk | Ukuran awal | Parameter |
|---|---|---|---|---|---|
| `hatch.ground` | Permukaan tanah | Batas tanah atau tumpuan tetap. | Garis dengan arsiran 45° pendek di satu sisi. | 40 mm, arsiran 2,5 mm | Panjang, sisi arsiran |
| `hatch.soil` | Tanah (potongan) | Bidang tanah pada potongan. | Kelompok tiga garis miring pendek, berselang-seling per baris, dibatasi garis permukaan. | 40 × 16 mm | Lebar, tinggi |

## E. Garis as dan sumbu

| Kode | Nama | Arti | Bentuk | Ukuran awal | Parameter |
|---|---|---|---|---|---|
| `axis.grid` | Garis as dengan bulatan | As kolom atau dinding pada denah dan potongan. | Garis titik-strip tipis dengan lingkaran berisi nama as di ujungnya. | Lingkaran ⌀ 8 mm, garis 24 mm | Nama (A, B, 1, 2, …), bulatan di satu atau dua ujung, panjang |
| `axis.center` | Garis sumbu | Sumbu simetri atau garis tengah. | Garis titik-strip tipis, tanda CL opsional. | 44 mm | Panjang, tanda CL |

## F. Penampang

| Kode | Nama | Arti | Bentuk | Ukuran awal (skala gambar) | Parameter |
|---|---|---|---|---|---|
| `section.rect` | Persegi | Penampang beton persegi. | Persegi panjang bergaris tepi. | 16 × 24 mm | b, h |
| `section.i` | Profil I / WF | Penampang baja I atau WF. | Bentuk I terisi: dua sayap dan satu badan. | h 24, b 14, tw 1,2, tf 1,8 mm | h, b, tw, tf |
| `section.channel` | Kanal C | Penampang baja kanal. | Bentuk C terisi. | h 24, b 9, tw 1,4, tf 1,8 mm | h, b, tw, tf; arah bukaan |
| `section.angle` | Siku L | Penampang baja siku. | Bentuk L terisi. | 16 × 16, t 1,8 mm | a, b, t; arah |
| `section.pipe` | Pipa | Penampang pipa bulat. | Cincin terisi di antara dua lingkaran. | D 20, t 1,4 mm | D, t |
| `section.rebar` | Penampang bertulang | Penampang beton dengan sengkang dan tulangan memanjang. | Persegi beton, sengkang bersudut bulat dengan kait 135° di satu sudut, tulangan berupa titik terisi di dalam sengkang. | 20 × 28 mm, selimut 2,5 mm, 3 + 3 tulangan | b, h, selimut, jumlah tulangan atas dan bawah, ⌀ tulangan |
| `section.bar` | Tulangan | Satu batang tulangan pada potongan. | Titik terisi. | ⌀ sesuai diameter dalam skala gambar | ⌀ (D10, D13, D16, D19, …) |
| `section.stirrup` | Sengkang | Sengkang tertutup dengan kait 135°. | Persegi bersudut bulat dengan dua garis kait pendek miring ke dalam di satu sudut. | 16 × 24 mm | b, h, letak kait |

## G. Saluran terbuka (hidrologi dan hidraulika)

Ditambahkan atas permintaan pemilik repositori (21 Desember 2026), untuk sketsa penampang saluran.

| Kode | Nama | Arti | Bentuk | Ukuran awal | Titik acuan | Parameter |
|---|---|---|---|---|---|---|
| `channel.rect` | Saluran persegi | Saluran berdinding tegak (pasangan atau beton). | Dasar dan dua dinding tegak, arsiran tanah 45° di sisi luar, muka air dengan tanda ▽. | 30 × 15 mm | Dasar saluran (titik terendah) | Kedalaman air (% dari tinggi) |
| `channel.trapezoid` | Saluran trapesium | Saluran tanah dengan tebing miring. | Dasar dan dua tebing miring 1 : m, arsiran tanah, muka air ▽. | 40 × 15 mm, m = 1 | Dasar saluran | Kedalaman air, kemiringan tebing m |
| `channel.triangle` | Saluran segitiga | Saluran V, misalnya saluran tepi jalan. | Dua tebing bertemu di dasar, arsiran tanah, muka air ▽. | 30 × 15 mm | Dasar saluran | Kedalaman air |
| `channel.compound` | Saluran tampang ganda | Saluran utama di antara dua bantaran banjir. | Saluran utama (lebar 2/5, dalam 1/2 tinggi) dan dua bantaran, tiap tebing 1 : m, arsiran tanah, muka air ▽ (di atas bantaran bila kedalaman lebih dari separuh). | 60 × 16 mm, m = 1 | Dasar saluran utama | Kedalaman air, kemiringan tebing m |
| `channel.parabolic` | Saluran parabola | Saluran alam atau saluran berlapis rumput. | Dasar berbentuk parabola, arsiran tanah, muka air ▽. | 36 × 14 mm | Dasar saluran | Kedalaman air |
| `channel.culvert` | Gorong-gorong | Saluran tertutup bulat yang terisi sebagian. | Lingkaran dengan tali busur muka air dan tanda ▽. | ⌀ 20 mm | Dasar (invert) | Kedalaman air |
| `water.level` | Tanda muka air | Muka air di mana saja (sungai, waduk, muka air tanah). | Segitiga menghadap ke bawah di atas muka air, dua garis pendek di bawahnya. | 6 × 5 mm | Ujung segitiga (muka air) | — |

Kedalaman air diatur di Canvas › Channel dalam persen dari tinggi saluran (bawaan 60 %). Kemiringan tebing ditulis sebagai 1 : m (bawaan m = 1, paling landai 1 : 10). Lebar dan tinggi saluran mengikuti bingkainya. Label (misalnya "MAT +12,50" atau "b = 2,00 m") memakai label shape.

## Urutan pengerjaan yang diusulkan

1. **Tahap 4a**: tumpuan (A), elemen (B), beban (C), dan arsiran (D).
2. **Tahap 4b**: garis as (E) dan penampang (F), termasuk parameter ukuran penampang.

Simbol *(usulan)* hanya dikerjakan bila disetujui.

## H. Electrical Engineering (24 Desember 2026)

Kelompok **Electrical Engineering** di tab Canvas berisi 46 simbol, dengan kode `elec.…`. Aturan umumnya sama dengan simbol sipil: digambar dari geometri sendiri, ditempatkan pada titik acuan yang menempel ke titik snap, bisa diputar, dibalik, dan diberi label. Komponen yang dilalui kabel punya terminal di sisi kiri dan kanan bingkainya pada satu ketinggian, dan titik acuannya adalah terminal kiri.

| Keluarga | Simbol |
|---|---|
| Sources | Cell, Battery, DC Source, AC Source, Current Source, Earth, Chassis Ground |
| Passive Components | Resistor (kotak, IEC), Resistor (Zigzag), Variable Resistor, Potentiometer, Capacitor, Polarized Capacitor, Inductor, Transformer, Fuse, Lamp |
| Switches and Protection | Switch (Open), Switch (Closed), Two-Way Switch, Push Button, Contact (Normally Open), Contact (Normally Closed), Relay Coil, Circuit Breaker, Isolator |
| Semiconductors | Diode, LED, Zener Diode, Thyristor, NPN Transistor, PNP Transistor, Operational Amplifier |
| Machines and Meters | Motor, Generator, Voltmeter, Ammeter, Wattmeter |
| Installation | Socket Outlet, Wall Switch, Distribution Board, Antenna |
| Wiring | Wire, Junction, Crossing (No Connection), Terminal |

Belum termasuk: gerbang logika, simbol tiga fasa, dan simbol diagram satu garis.

## Referensi konvensi

- Simbol tumpuan, beban, dan rangka batang mengikuti idealisasi yang umum di buku dan kuliah analisis struktur: sendi menahan dua arah geser, rol satu arah, dan jepit menahan geser serta putaran.
- Garis titik-strip untuk garis as dan sumbu, serta garis tipis untuk arsiran, mengikuti jenis garis yang lazim pada gambar teknik (seri ISO 128). Isi standar ISO tidak disalin.
- Kait sengkang 135° mengikuti praktik detail tulangan yang umum di Indonesia.
- Simbol listrik mengikuti bentuk yang lazim di buku teks rangkaian listrik dan seri IEC 60617. Isi standar tidak disalin; gambarnya dibuat sendiri.
