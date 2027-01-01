# นโยบายความปลอดภัยและมาตรการป้องกันภัยคุกคามทางไซเบอร์ (RJ.VaxClinic v3.2.0)

โปรเจกต์นี้ออกแบบด้วยแนวคิด **Defense-in-Depth** และใช้ **100% Rust (Memory-Safe)** เพื่อลดความเสี่ยงจากการโจมตีและการยึดระบบ:

## 1. ความปลอดภัยฝั่งเว็บแอป (Leptos WASM PWA)
- **Strict Content Security Policy (CSP)**: ป้องกัน XSS และการฉีดสคริปต์แปลกปลอม โดยไม่มี Inline `<script>` และอนุญาตเชื่อมต่อเฉพาะ `'self'` และ `https://api.github.com`
- **No Plaintext Passwords**: เก็บรหัสผ่านผู้ดูแลระบบเป็น **Double-Salted SHA-256** พร้อมการเปรียบเทียบแบบ Constant-Time เพื่อป้องกัน Timing Attack
- **Persistent Rate Limiting**: จำกัดการลองรหัสผ่านผิด (5 ครั้ง → ล็อก 30 วิ, 8 ครั้ง → 2 นาที, 10+ ครั้ง → 15 นาที) โดยเก็บสถานะใน `localStorage` ทำให้รีเฟรชหน้าเว็บเพื่อหลบการล็อกไม่ได้
- **TOTP RFC 6238 + Replay Protection**: รองรับ Google Authenticator (6 หลัก) และจำ Time-step ล่าสุดที่ใช้ไปแล้วเพื่อกันการนำรหัสเดิมมาใช้ซ้ำ
- **Auto-Lock Admin Session (15 นาที)**: สิทธิ์ผู้ดูแลระบบจะล็อกอัตโนมัติหากไม่มีการใช้งานเกิน 15 นาที และเก็บ GitHub Token ใน `sessionStorage` เท่านั้น (ปิดเบราว์เซอร์แล้วหายทันที ไม่ค้างบนเครื่องสาธารณะ)
- **Strict Input Validation**: ตรวจสอบรูปแบบวันที่ (`YYYY-MM-DD`, ปี 2025–2040), จำกัดความยาวชื่อวันหยุด (≤ 80 ตัวอักษร), ตัดอักขระควบคุม และจำกัดจำนวนรายการใน `clinic_state.json` เพื่อป้องกัน Memory/Storage DoS

## 2. ความปลอดภัยฝั่ง GitHub Actions & Supply Chain
- **Least-Privilege Permissions**: Job ทดสอบมีสิทธิ์ `contents: read` เท่านั้น และบังคับผ่าน `cargo test` + `cargo clippy` ก่อน Deploy เสมอ
- **Zero Secrets in Repository**: ไฟล์ `crates/esp32-eink/cfg.toml` ถูกกันไว้ใน `.gitignore` ห้ามอัปโหลดรหัสผ่าน Wi-Fi หรือ GitHub PAT ขึ้น Repository เด็ดขาด
- **แนะนำการตั้งค่าบน GitHub**:
  - เปิด **2FA** บนบัญชี GitHub ของผู้ดูแล
  - ใช้ **Fine-Grained Personal Access Token** ที่จำกัดสิทธิ์เฉพาะ Repository `RjVaxClinic_appointment_dashboard` และสิทธิ์ `Contents: Read and write` เท่านั้น
  - ตั้ง **Branch Protection Rule** ให้สาขา `main` ป้องกันการ Force Push

## 3. ความปลอดภัยฝั่งฮาร์ดแวร์ ESP32-S3 E-Ink (Rust Firmware)
- **HTTPS + Root CA Verification**: ดาวน์โหลด `daily_note.bmp` ผ่าน TLS ที่ตรวจสอบใบรับรองด้วย Mozilla CA Bundle เท่านั้น ป้องกัน Man-in-the-Middle (MITM)
- **BMP Bounds & Header Validation**: ตรวจสอบขนาดไฟล์ (≤ 400 KB), Signature `BM`, ขนาดภาพ `400×300`, `24-bit` ก่อนอ่านพิกเซล ป้องกัน Buffer Overflow และ OOM Crash
- **Watchdog & Fail-Safe Sleep**: หาก Wi-Fi หรือเซิร์ฟเวอร์ขัดข้อง บอร์ดจะกลับเข้า Deep Sleep อัตโนมัติไม่ค้างหรือกินแบตเตอรี่หมด
