//! RJ.VaxClinic v4.3.1 — 100% Rust ESP32-S3 E-Ink Firmware
//! Refreshes daily at 15:05 ICT (5 minutes after GitHub Actions builds daily_note.bmp at 15:00 ICT).

mod bmp;
mod epd4in2b_v2;

use anyhow::{bail, Result};
use bmp::{decode_bmp_to_eink_planes, MAX_BMP_BYTES};
use embedded_svc::http::client::Client as HttpClient;
use embedded_svc::wifi::{AuthMethod, ClientConfiguration, Configuration};
use epd4in2b_v2::Epd4in2bV2;
use esp_idf_hal::delay::FreeRtos;
use esp_idf_hal::gpio::{PinDriver, Pull};
use esp_idf_hal::peripherals::Peripherals;
use esp_idf_hal::spi::{config::Config as SpiConfig, SpiDeviceDriver, SpiDriver, SpiDriverConfig};
use esp_idf_hal::units::FromValueType;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::http::client::{Configuration as HttpConfig, EspHttpConnection};
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sntp::{EspSntp, SyncStatus};
use esp_idf_svc::wifi::{BlockingWifi, EspWifi};
use log::{error, info, warn};
use std::time::{SystemTime, UNIX_EPOCH};

#[toml_cfg::toml_config]
pub struct AppConfig {
    #[default("")]
    wifi_ssid: &'static str,
    #[default("")]
    wifi_pass: &'static str,
    #[default("https://9Makham-GolF.github.io/RjVaxClinic_appointment_dashboard/daily_note.bmp")]
    bmp_url: &'static str,
}

const ICT_OFFSET_SECS: u64 = 7 * 3600;
const TARGET_REFRESH_SECS_OF_DAY: u64 = 15 * 3600 + 5 * 60; // 15:05:00 ICT
const FALLBACK_SLEEP_SECS: u64 = 3600; // Retry in 1 hour if Wi-Fi/HTTPS fails

fn seconds_until_next_1505_ict() -> u64 {
    let now_utc = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if now_utc < 1_700_000_000 {
        return FALLBACK_SLEEP_SECS;
    }
    let ict_secs = now_utc + ICT_OFFSET_SECS;
    let secs_today = ict_secs % 86_400;
    let wait = if secs_today < TARGET_REFRESH_SECS_OF_DAY {
        TARGET_REFRESH_SECS_OF_DAY - secs_today
    } else {
        (86_400 - secs_today) + TARGET_REFRESH_SECS_OF_DAY
    };
    wait.clamp(300, 86_400)
}

fn enter_deep_sleep(seconds: u64) -> ! {
    info!("Entering ESP32-S3 Deep Sleep for {} seconds...", seconds);
    unsafe {
        // Wake on timer AND on GPIO6 LOW (magnetic pogo dock attach)
        esp_idf_sys::esp_sleep_enable_timer_wakeup(seconds * 1_000_000);
        esp_idf_sys::esp_sleep_enable_ext0_wakeup(6, 0);
        esp_idf_sys::esp_deep_sleep_start();
    }
}

fn download_bmp_https(url: &str) -> Result<Vec<u8>> {
    if !url.starts_with("https://") {
        bail!("Refusing insecure non-HTTPS URL: {}", url);
    }
    let http_cfg = HttpConfig {
        use_global_ca_store: true,
        crt_bundle_attach: Some(esp_idf_sys::esp_crt_bundle_attach),
        timeout: Some(std::time::Duration::from_secs(20)),
        ..Default::default()
    };
    let conn = EspHttpConnection::new(&http_cfg)?;
    let mut client = HttpClient::wrap(conn);
    let request = client.get(url)?;
    let mut response = request.submit()?;
    let status = response.status();
    if status != 200 {
        bail!("HTTPS GET failed with status {}", status);
    }

    let mut buf = Vec::with_capacity(365_000);
    let mut chunk = [0u8; 4096];
    loop {
        let n = response.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        if buf.len() + n > MAX_BMP_BYTES {
            bail!("BMP payload exceeded MAX_BMP_BYTES security cap");
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(buf)
}

fn run() -> Result<u64> {
    let cfg = APP_CONFIG;
    let peripherals = Peripherals::take()?;
    let sys_loop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take()?;

    // 1. Check Pogo Pin 9: DOCK_DETECT (GPIO 6, Active LOW)
    let mut dock_detect = PinDriver::input(peripherals.pins.gpio6)?;
    dock_detect.set_pull(Pull::Up)?;
    FreeRtos::delay_ms(20);
    if dock_detect.is_high() {
        warn!("E-Ink display is undocked (GPIO 6 HIGH). Sleeping until docked...");
        return Ok(FALLBACK_SLEEP_SECS);
    }
    info!("Pogo dock detected (GPIO 6 LOW). Starting refresh...");

    // 2. Connect Wi-Fi (WPA2/WPA3 Personal)
    let mut wifi = BlockingWifi::wrap(
        EspWifi::new(peripherals.modem, sys_loop.clone(), Some(nvs))?,
        sys_loop,
    )?;
    wifi.set_configuration(&Configuration::Client(ClientConfiguration {
        ssid: cfg.wifi_ssid.try_into().map_err(|_| anyhow::anyhow!("Invalid SSID"))?,
        password: cfg.wifi_pass.try_into().map_err(|_| anyhow::anyhow!("Invalid Wi-Fi pass"))?,
        auth_method: AuthMethod::WPA2Personal,
        ..Default::default()
    }))?;
    wifi.start()?;
    wifi.connect()?;
    wifi.wait_netif_up()?;
    info!("Wi-Fi connected.");

    // 3. Sync NTP Time (for exact 15:05 ICT daily wake-up)
    let sntp = EspSntp::new_default()?;
    for _ in 0..30 {
        if sntp.get_sync_status() == SyncStatus::Completed {
            break;
        }
        FreeRtos::delay_ms(250);
    }

    // 4. Download & strictly validate 400x300 3-color BMP over HTTPS
    info!("Downloading BMP from {}", cfg.bmp_url);
    let raw_bmp = download_bmp_https(cfg.bmp_url)?;
    let planes = decode_bmp_to_eink_planes(&raw_bmp)?;
    info!("BMP validated ({} bytes). Updating Waveshare 4.2-inch E-Ink...", raw_bmp.len());

    // 5. Push to Waveshare 4.2" B V2 via SPI (10-Pin Pogo Pinout)
    let spi_drv = SpiDriver::new(
        peripherals.spi2,
        peripherals.pins.gpio12, // SCK (Pin 3)
        peripherals.pins.gpio11, // MOSI (Pin 4)
        Option::<esp_idf_hal::gpio::AnyIOPin>::None,
        &SpiDriverConfig::new(),
    )?;
    let spi_dev = SpiDeviceDriver::new(
        spi_drv,
        Some(peripherals.pins.gpio10), // CS (Pin 5)
        &SpiConfig::new().baudrate(4.MHz().into()),
    )?;
    let dc = PinDriver::output(esp_idf_hal::gpio::AnyOutputPin::from(peripherals.pins.gpio9))?;  // DC (Pin 6)
    let rst = PinDriver::output(esp_idf_hal::gpio::AnyOutputPin::from(peripherals.pins.gpio8))?; // RST (Pin 7)
    let busy = PinDriver::input(esp_idf_hal::gpio::AnyInputPin::from(peripherals.pins.gpio7))?;  // BUSY (Pin 8)

    let mut epd = Epd4in2bV2::new(spi_dev, dc, rst, busy);
    epd.init()?;
    epd.display_planes(&planes)?;
    epd.deep_sleep()?;
    info!("E-Ink updated and placed in hardware deep sleep.");

    let _ = wifi.disconnect();
    let _ = wifi.stop();

    Ok(seconds_until_next_1505_ict())
}

fn main() {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let sleep_secs = match run() {
        Ok(s) => s,
        Err(e) => {
            error!("Refresh cycle failed: {:?}", e);
            FALLBACK_SLEEP_SECS
        }
    };
    enter_deep_sleep(sleep_secs);
}
