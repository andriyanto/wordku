# Roadmap fitur Canvas

Status: 22 Desember 2026. Fitur **Canvas** menyediakan blok gambar selebar area kerja di dalam dokumen, dengan latar kertas milimeter, untuk sketsa dan diagram. Canvas disisipkan lewat **Insert › Canvas**. Dokumen ini membagi pekerjaannya per tahap. Satu tahap biasanya satu pull request.

Status tahap: ✅ selesai · 🔄 sedang dikerjakan · ⏳ belum dimulai.

## Keputusan yang sudah diambil

| Hal | Keputusan |
|---|---|
| Bentuk | Blok selebar area kerja (antar-margin), sendirian di paragrafnya. Tinggi bisa diubah dengan menarik pegangan di tengah tepi bawah. |
| Latar | Kertas milimeter: garis setiap 1 mm, garis lebih tebal setiap 5 mm dan 10 mm. Hanya tampil di layar, tidak ikut dicetak, diekspor ke PDF, atau tampil di Word. |
| Snap | Shape yang digambar, digeser, atau diubah ukurannya menempel ke titik snap: setiap 1, 5, atau 10 mm, tampil sebagai titik di kertas. Bisa dimatikan. Langkah garis grid terpisah: 0,5, 1, 2, 5, atau 10 mm. |
| Menu | Tombol **Canvas** di tab Insert, kelompok Illustrations. Tab **Canvas** kontekstual muncul saat canvas dipilih. |
| Isi tab Canvas | Shapes standar, Lines, Text Box, Grid, dan Size. Menyusul: kelompok **Civil Engineering** dan **Dimension**. |
| Nama blok | Caption di tengah bawah: "Gambar" + nomor otomatis (`SEQ`), lalu keterangan bebas, misalnya "Gambar 3 – Denah balok". Ikut Daftar Gambar dan rujukan silang. Labelnya "Figure" bila region bukan Indonesia. |
| Label shape | Setiap shape bisa diberi label, dengan posisi tengah, atas, bawah, kiri, atau kanan. Label ikut berpindah bersama shape-nya. |
| Dimensi | Shape garis ukur dengan label yang diketik manual. Ujungnya bisa dipilih: panah, tick, atau titik. |
| Panel | Panel kanan seperti panel Formula: daftar nama blok (dari caption), daftar shape di canvas aktif, serta pengaturan grid dan snap. |
| Di Microsoft Word | Tampil sebagai Drawing Canvas biasa tanpa latar milimeter, dengan caption biasa. Penandanya ekstensi `urn:wordku:canvas-grid` di dalam `wpc:extLst`. |

## Tahapan

### Tahap 1. Blok Canvas ✅ (PR #97)

- `insert.canvasBlock`: canvas selebar teks, tinggi 60 mm, caption "Gambar n" di tengah bawahnya.
- Latar milimeter hanya di layar (`CanvasGrid`), disimpan di DOCX sebagai ekstensi.
- Tab kontekstual Canvas: Shapes, Lines, Text Box, Grid (Show Grid, Snap to Grid, Grid Step), Size (tinggi dalam mm).
- Shape yang digambar di canvas jatuh di tempat ia digambar, menempel ke grid.
- Canvas tidak bisa digeser atau diputar dengan mouse. Satu pegangan di tengah tepi bawah untuk mengubah tinggi.
- Uji: engine (sisip, caption bernomor, label menurut region, gambar di tempat dan snap, tinggi, grid), layout (grid hanya di layar), DOCX (round trip, nilai langkah yang tidak wajar), ribbon (tab kontekstual).

### Tahap 2. Snap, label, dan Arrange ✅ (PR #98, #99, dan PR Arrange)

- ✅ Titik snap terpisah dari langkah grid: setiap 1, 5, atau 10 mm (Canvas › Grid › Snap Every), tampil sebagai titik di kertas selama snap aktif, hanya di layar.
- ✅ Shape yang digeser atau diubah ukurannya di canvas menempel ke titik snap, juga selama di-drag.
- ✅ Label per shape dengan pilihan posisi (Canvas › Label): kotak teks yang ikut bergerak bersama shape-nya dan ikut terhapus bersamanya.
- ✅ Arrange: rata, sebar, urutan depan/belakang untuk shape yang dipilih (Shift+klik menambah pilihan). Mengelompokkan shape di dalam canvas belum: grup di dalam canvas belum bisa dipilih, diberi label, atau digeser sendiri.

### Tahap 3. Dimensi ✅ (PR #101)

- Garis ukur (Canvas › Dimension): garis, batang pendek melintang di tiap ujung, ujung panah, tick, atau titik, dan ukurannya diketik sebagai label. Ujung menempel ke titik snap; lurus mendatar atau tegak bila hampir. Saat dipanjangkan, ujungnya tidak ikut melar.

### Tahap 4. Civil Engineering ✅ (PR #103 dan PR 4b)

Pustaka simbolnya (arti, bentuk, ukuran, titik acuan, parameter) ada di [`canvas-symbols.md`](canvas-symbols.md). Pemilik menyetujui daftarnya, termasuk tiga simbol usulan.

- ✅ 4a: tumpuan (sendi, rol, jepit, sendi dalam, pegas), elemen (balok, kolom, rangka batang Pratt), beban (terpusat, merata, segitiga, trapesium, momen), arsiran (permukaan tanah, tanah). Tab Canvas › Civil Engineering › Symbols; klik menaruh titik acuan simbol, drag menggambar ukurannya; Rotate 90° dan Flip.
- ✅ 4b: garis as dengan bulatan nama (nama di dalam bulatan, juga saat diputar), garis sumbu (CL), penampang persegi, I/WF, kanal, siku, pipa, penampang bertulang, tulangan, sengkang. Canvas › Section mengatur tebal badan dan sayap, tebal dinding, selimut, diameter tulangan, dan jumlah tulangan atas dan bawah (paling banyak 20).
- ✅ 4c: saluran terbuka untuk sketsa hidrologi dan hidraulika (persegi, trapesium, segitiga, tampang ganda, parabola, gorong-gorong, tanda muka air). Canvas › Channel mengatur kedalaman air dan kemiringan tebing.

### Tahap 5. Panel Canvas ✅

- Panel kanan (View › Show › Canvas Pane), terbuka sendiri saat canvas dipilih, seperti panel Formula.
- Tab Canvases: daftar blok menurut caption ("Gambar 2 – Denah") dan halamannya; klik untuk memilih blok.
- Tab Shapes: daftar shape di canvas aktif beserta labelnya; klik untuk memilih, Shift+klik untuk menambah pilihan.
- Tab Grid: tampil kertas, langkah grid, snap, dan jarak snap.

### Tahap 6. Manual ✅

- Panduan Canvas dalam format Word, dengan screenshot (edisi 1, 22 Desember 2026): menyisipkan canvas, kertas dan snap, shape, label, garis ukur, simbol Civil Engineering, penampang, saluran terbuka, Arrange, panel Canvas, contoh balok sederhana, serta tampilan di Word, PDF, dan cetak. Berkasnya [`docs/manual/Panduan_Canvas_WordKu.docx`](manual/Panduan_Canvas_WordKu.docx).
