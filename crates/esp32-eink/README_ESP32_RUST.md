# เฟิร์มแวร์ ESP32-S3 + Waveshare 4.2" E-Ink (100% Rust)

## การเชื่อมต่อ 10-Pin Magnetic Pogo Connector
| ขา Pogo | สัญญาณ | ขา ESP32-S3 |
| :---: | :--- | :--- |
| 1 | 3.3V | 3V3 |
| 2 | GND | GND |
| 3 | SCK | GPIO 12 |
| 4 | MOSI | GPIO 11 |
| 5 | CS | GPIO 10 |
| 6 | DC | GPIO 9 |
| 7 | RST | GPIO 8 |
| 8 | BUSY | GPIO 7 |
| 9 | DOCK DETECT | GPIO 6 (Active LOW + Pull-Up) |
| 10 | AUX 5V | VBUS |

## วิธีติดตั้งเครื่องมือและแฟลช (ทำครั้งเดียว)
1. ติดตั้ง Rust + Xtensa toolchain สำหรับ ESP32-S3:
   ```bash
   cargo install espup espflash ldproxy
   espup install
   ```
   *(บน Windows เปิด PowerShell ใหม่หรือรัน `export-esp.ps1`, บน macOS/Linux รัน `. ~/export-esp.sh`)*
2. คัดลอกไฟล์ตั้งค่า Wi-Fi (ไฟล์นี้ถูกกันไว้ใน `.gitignore` ไม่หลุดขึ้น GitHub):
   ```bash
   cd crates/esp32-eink
   cp cfg.toml.example cfg.toml
   ```
   แล้วแก้ไข `wifi_ssid` และ `wifi_pass` ใน `cfg.toml`
3. เสียบสาย USB-C เข้าบอร์ด ESP32-S3 แล้วแฟลช:
   ```bash
   cargo espflash flash --release --monitor
   ```

## รอบการทำงานอัตโนมัติ (15:00 น. ทุกวัน)
- **15:00 น. (ICT):** GitHub Actions สร้างไฟล์ `daily_note.bmp` ของวันทำการถัดไปอัตโนมัติ
- **15:05 น. (ICT):** บอร์ด ESP32-S3 ตื่นจาก Deep Sleep → ตรวจขา `GPIO 6` → โหลดภาพผ่าน **HTTPS (TLS ตรวจใบรับรอง)** → ตรวจสอบ Header/ขนาดไฟล์ BMP → อัปเดตจอ 3 สี → กลับเข้า Deep Sleep ยาวจนถึง `15:05 น.` วันถัดไป (หรือตื่นทันทีเมื่อนำจอมาประกบแม่เหล็ก)
