# นโยบายความปลอดภัยไซเบอร์ (RJ.VaxClinic v4.5.0)

## 1. ความปลอดภัยระดับโค้ดและหน่วยความจำ
- **Rust Memory-Safe (`#![forbid(unsafe_code)]`)** บังคับใช้ใน `rjvax-core`, `rjvax-eink-gen` และ `rjvax-holiday-sync`
- ตรวจสอบคุณภาพและความปลอดภัยอัตโนมัติใน CI ด้วย `cargo test` และ `cargo clippy -- -D warnings` ก่อนดีพลอยทุกครั้ง
- ตรวจสอบรูปแบบวันที่ (`YYYY-MM-DD`), ตัดอักขระควบคุม (Control Characters) และจำกัดขนาดข้อมูลทุกช่องรับค่าใน `rjvax-core`

## 2. การยืนยันตัวตนและจัดการอุปกรณ์ผู้ดูแลระบบ (Admin)
- **WebAuthn Level 2 (Passkey & Biometrics):** บันทึก **Public Key (SPKI)** ตอนลงทะเบียน และตรวจสอบครบทุกชั้นเมื่อเข้าสู่ระบบ ได้แก่ `origin`, `challenge`, `rpIdHash` (SHA-256 ของโดเมน), ธง `UP + UV` (ยืนยันตัวตนด้วยไบโอเมตริกซ์/PIN) และ **ตรวจสอบลายเซ็นดิจิทัล ECDSA P-256 / RS256** ผ่าน WebCrypto (`crypto.subtle.verify`)
- **Admin Device Management:** สามารถดูรายการอุปกรณ์ที่ได้รับอนุญาต ระงับสิทธิ์ชั่วคราว หรือถอนสิทธิ์ถาวรได้ทันที พร้อมบันทึกเวลาใช้งานล่าสุดและประวัติใน **Audit Log** (`LOGIN_PASSKEY`, `ADD_PASSKEY`, `TOGGLE_PASSKEY`, `REMOVE_PASSKEY`)
- **2FA (RFC 6238 TOTP):** สร้างรหัสลับด้วย CSPRNG และวาด QR Code แบบ SVG ออฟไลน์ 100% ภายใน WebAssembly (รหัสลับไม่ส่งออกไปยังเซิร์ฟเวอร์ภายนอก) พร้อมระบบป้องกัน Replay Attack
- **รหัสผ่านและเซสชัน:** เก็บเฉพาะแฮช **Double-Salted SHA-256**, เปรียบเทียบแบบ Constant-Time, มี Persistent Rate Limiter ล็อกชั่วคราวเมื่อกรอกผิดเกินกำหนด และล็อกสิทธิ์ Admin อัตโนมัติเมื่อไม่ใช้งานครบ 15 นาที

## 3. นโยบายเว็บแอปและการซิงค์ข้อมูล
- **Strict Content Security Policy (CSP):** `default-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self';` จำกัดปลายทางเครือข่ายเฉพาะ `'self'`, `https://api.github.com` และ `https://raw.githubusercontent.com` พร้อม `referrer: no-referrer`
- **GitHub Fine-Grained PAT:** ใช้สิทธิ์แบบ Least Privilege (เฉพาะ `Contents` และ `Actions` ของ Repository นี้เท่านั้น) จัดเก็บใน `localStorage` ของเครื่อง Admin ที่เชื่อถือได้ (ไม่เคยถูกคอมมิตขึ้น GitHub) และมีปุ่ม **ล้าง Token** ให้ลบออกจากเครื่องได้ทันที
- **การสำรองข้อมูลและอัปเดตเวอร์ชัน:** แยก `clinic_state.example.json` ออกจาก `clinic_state.json` จริง และสำรองข้อมูลอัตโนมัติใน `backups/` ทุกสัปดาห์

## 4. ความปลอดภัยฝั่งฮาร์ดแวร์ ESP32-S3
- เชื่อมต่อผ่าน **HTTPS พร้อมตรวจสอบ Root CA Certificate Bundle**
- ตรวจสอบความถูกต้องของ BMP Header และขนาดไฟล์ (`400×300`) ก่อนเขียนลงหน่วยความจำจอ E-Ink
- ไฟล์รหัสผ่าน Wi-Fi (`crates/esp32-eink/cfg.toml`) ถูกกันไว้ใน `.gitignore` เพื่อป้องกันการหลุดขึ้น Repository

### บทบาทผู้ช่วยผู้ดูแลระบบ (Assistant Admin — v4.5.0)
- **Least Privilege**: บัญชีผู้ช่วยสามารถเข้าสู่ระบบด้วยชื่อผู้ใช้และรหัสผ่าน (เก็บแบบ Salted SHA-256) และมีสิทธิ์เฉพาะการเพิ่ม/ระงับ/เปิดใช้วันหยุดและวันเปิดให้บริการเฉพาะกิจเท่านั้น ไม่สามารถเข้าถึงการจัดการอุปกรณ์ Passkey, 2FA, GitHub PAT, โหมดเกลี่ยนัด หรือการจัดการบัญชีผู้ช่วยอื่น
- **Destructive Action Confirmation**: ทุกการระงับ ลบ ถอนสิทธิ์อุปกรณ์ ปิด 2FA หรือล้าง Token ต้องผ่านหน้าต่างยืนยันซ้ำ (Confirmation Modal) ก่อนดำเนินการ และบันทึก Audit Log ระบุชื่อผู้ทำรายการทุกครั้ง

### การยกระดับการเข้ารหัสและหัวข้อ CSP (v4.5.0)
- **Key-Stretched Password Hashing (`v2$`)**: รหัสผ่านใหม่ของ Admin และบัญชีผู้ช่วยทั้งหมดถูกแฮชใน Rust ด้วย **60,000-round Iterated Salted SHA-256** (`v2$...`) เพื่อต้านทานการเดารหัสผ่านแบบ Offline Brute-Force แม้ไฟล์ `clinic_state.json` จะอยู่บน Public Repository โดยยังคงตรวจสอบแฮช `v1` เดิมได้อย่างต่อเนื่องไม่กระทบข้อมูลจริง
- **Constant-Time Verification**: ใช้การเปรียบเทียบระดับไบต์แบบ Constant-Time (`constant_time_eq`) ทั้งใน `verify_password` และ `verify_totp_with_step` พร้อมจำกัดความยาวรหัสผ่านไม่เกิน 128 ตัวอักษรเพื่อป้องกัน DoS
- **Hardened CSP**: เพิ่ม `worker-src 'self'`, `manifest-src 'self'`, และ `upgrade-insecure-requests` ใน `index.html`
- **Per-Assistant Passkey Isolation (v4.5.0)**: อุปกรณ์ Biometrics ของผู้ช่วยแต่ละคนเก็บ Public Key (`public_key_spki`) แยกใน `AssistantUser.passkeys` ป้องกันการใช้ Credential ID ซ้ำข้ามบัญชี และตรวจสอบสิทธิ์ตามเจ้าของ Credential ID อย่างเข้มงวด (Passkey ของผู้ช่วยไม่สามารถยกระดับสิทธิ์เป็น Admin ได้ และถูกบล็อกทันทีหาก Admin ระงับบัญชีหรือล้าง Biometrics)
