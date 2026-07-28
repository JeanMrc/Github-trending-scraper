maturin develop --release"""
========================================================
  WEB SCRAPING - GITHUB TRENDING REPOSITORIES (Rust Core)
  Mata Kuliah : Rekayasa Fitur
  Sumber Data : https://github.com/trending
  Metode      : Web Crawling / Scraping (Rust + PyO3, concurrent)
  Topik       : Data Teknologi - Repositori Populer
========================================================
"""

import datetime
import os
import time

import pandas as pd
import trending_core  # modul hasil kompilasi dari src/lib.rs (maturin develop)

# ─── KONFIGURASI ────────────────────────────────────────
PERIODS = ["daily", "weekly", "monthly"]   # periode trending

# "" = halaman trending tanpa filter bahasa. Bahasa di bawah dipilih karena
# slug URL-nya di GitHub tidak butuh percent-encoding (c++ dan c# butuh
# encoding khusus, makanya tidak dimasukkan biar pembuatan URL tetap simpel)
LANGUAGES = [
    "",
    "python",
    "rust",
    "javascript",
    "typescript",
    "go",
    "java",
    "c",
    "ruby",
    "php",
    "swift",
    "kotlin",
]

MAX_CONCURRENT = 8   # jumlah request bersamaan, naikkan/turunkan sesuai kebutuhan
OUTPUT_DIR = os.path.dirname(os.path.abspath(__file__))   # folder yang sama dengan script


# ─── MAIN PROGRAM ───────────────────────────────────────
def main():
    total_halaman = len(PERIODS) * len(LANGUAGES)

    print("=" * 60)
    print("  GITHUB TRENDING SCRAPER (Rust Core)")
    print("  Rekayasa Fitur - Ujian Akhir Semester")
    print("=" * 60)
    print(f"[INFO] Total halaman yang akan diambil: {total_halaman}")
    print(f"[INFO] ({len(PERIODS)} periode x {len(LANGUAGES)} filter bahasa, bersamaan/concurrent)")

    start = time.perf_counter()
    try:
        records = trending_core.scrape_trending_batch(PERIODS, LANGUAGES, MAX_CONCURRENT)
    except Exception as e:
        print(f"[ERROR] Gagal mengambil data: {e}")
        return None, None
    elapsed = time.perf_counter() - start

    if not records:
        print("[ERROR] Tidak ada data yang didapat — cek koneksi internet / perubahan markup GitHub.")
        return None, None

    # ── Buat DataFrame ──
    df = pd.DataFrame(records)
    df["scraped_at"] = datetime.datetime.now().strftime("%Y-%m-%d %H:%M:%S")

    # ── Simpan ke CSV ──
    timestamp = datetime.datetime.now().strftime("%Y%m%d_%H%M%S")
    output_file = os.path.join(OUTPUT_DIR, f"github_trending_{timestamp}.csv")
    df.to_csv(output_file, index=False, encoding="utf-8-sig")

    print("\n" + "=" * 60)
    print(f"[SELESAI] Waktu pengambilan   : {elapsed:.2f} detik untuk {total_halaman} halaman")
    print(f"[SELESAI] Total data terkumpul : {len(df)} baris")
    print(f"[SELESAI] File tersimpan di    : {output_file}")
    print("=" * 60)

    # ── Preview data ──
    print("\n[PREVIEW] 5 baris pertama:")
    print(df.head().to_string(index=False))

    # ── Statistik sederhana ──
    print("\n[STATISTIK] Top 5 Bahasa Pemrograman:")
    lang_counts = df[df["language"] != "Unknown"]["language"].value_counts().head(5)
    for lang, count in lang_counts.items():
        print(f"  {lang:<20} : {count} repo")

    return df, output_file


# ─── JALANKAN ───────────────────────────────────────────
if __name__ == "__main__":
    df, output_file = main()