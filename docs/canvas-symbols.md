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

## Urutan pengerjaan yang diusulkan

1. **Tahap 4a**: tumpuan (A), elemen (B), beban (C), dan arsiran (D).
2. **Tahap 4b**: garis as (E) dan penampang (F), termasuk parameter ukuran penampang.

Simbol *(usulan)* hanya dikerjakan bila disetujui.

## Referensi konvensi

- Simbol tumpuan, beban, dan rangka batang mengikuti idealisasi yang umum di buku dan kuliah analisis struktur: sendi menahan dua arah geser, rol satu arah, dan jepit menahan geser serta putaran.
- Garis titik-strip untuk garis as dan sumbu, serta garis tipis untuk arsiran, mengikuti jenis garis yang lazim pada gambar teknik (seri ISO 128). Isi standar ISO tidak disalin.
- Kait sengkang 135° mengikuti praktik detail tulangan yang umum di Indonesia.
