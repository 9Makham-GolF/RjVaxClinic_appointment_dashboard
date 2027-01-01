# นโยบายความปลอดภัย (RJ.VaxClinic v3.3.0)

- **100% Rust Memory-Safe (`#![forbid(unsafe_code)]`)** ในฝั่ง Core, Web WASM และ E-Ink Generator
- **Strict CSP** จำกัดแหล่งที่มาของสคริปต์และปลายทาง API (`'self'` + `https://api.github.com`)
- **Double-Salted SHA-256** + Constant-Time Compare + Persistent Rate Limiting (`localStorage`)
- **RFC 6238 TOTP** พร้อม Replay Protection และ Auto-Lock สิทธิ์ Admin อัตโนมัติใน 15 นาที
- **GitHub Fine-Grained PAT** เก็บใน `sessionStorage` เท่านั้น (หายทันทีเมื่อปิดแท็บ)
- **ESP32-S3 Rust Firmware** บังคับ HTTPS + ตรวจ Root CA Bundle + ตรวจสอบขนาด/Header ของไฟล์ BMP ก่อนเขียนลงจอ
