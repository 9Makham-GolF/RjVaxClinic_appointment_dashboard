//! Pure-Rust SPI driver for Waveshare 4.2" B V2 (400x300, Black/White/Red) E-Ink display.
//! Pinout (10-Pin Magnetic Pogo Connector on ESP32-S3):
//!   SCK=GPIO12, MOSI=GPIO11, CS=GPIO10, DC=GPIO9, RST=GPIO8, BUSY=GPIO7

use crate::bmp::{EinkPlanes, PLANE_BYTES};
use anyhow::{bail, Result};
use esp_idf_hal::delay::FreeRtos;
use esp_idf_hal::gpio::{AnyInputPin, AnyOutputPin, Input, Output, PinDriver};
use esp_idf_hal::spi::SpiDeviceDriver;

pub struct Epd4in2bV2<'d, SPI> {
    spi: SPI,
    dc: PinDriver<'d, AnyOutputPin, Output>,
    rst: PinDriver<'d, AnyOutputPin, Output>,
    busy: PinDriver<'d, AnyInputPin, Input>,
}

impl<'d, 'a> Epd4in2bV2<'d, SpiDeviceDriver<'a, esp_idf_hal::spi::SpiDriver<'a>>> {
    pub fn new(
        spi: SpiDeviceDriver<'a, esp_idf_hal::spi::SpiDriver<'a>>,
        dc: PinDriver<'d, AnyOutputPin, Output>,
        rst: PinDriver<'d, AnyOutputPin, Output>,
        busy: PinDriver<'d, AnyInputPin, Input>,
    ) -> Self {
        Self { spi, dc, rst, busy }
    }

    fn send_command(&mut self, cmd: u8) -> Result<()> {
        self.dc.set_low()?;
        self.spi.write(&[cmd])?;
        Ok(())
    }

    fn send_data(&mut self, data: &[u8]) -> Result<()> {
        self.dc.set_high()?;
        // Send in safe 1024-byte SPI chunks
        for chunk in data.chunks(1024) {
            self.spi.write(chunk)?;
        }
        Ok(())
    }

    fn hardware_reset(&mut self) -> Result<()> {
        self.rst.set_high()?;
        FreeRtos::delay_ms(50);
        self.rst.set_low()?;
        FreeRtos::delay_ms(10);
        self.rst.set_high()?;
        FreeRtos::delay_ms(50);
        Ok(())
    }

    /// Wait until BUSY pin goes HIGH (idle), with 20s timeout so device never hangs
    fn wait_until_idle(&self) -> Result<()> {
        for _ in 0..2000 {
            if self.busy.is_high() {
                return Ok(());
            }
            FreeRtos::delay_ms(10);
        }
        bail!("E-Ink BUSY timeout after 20s")
    }

    pub fn init(&mut self) -> Result<()> {
        self.hardware_reset()?;
        self.send_command(0x04)?; // POWER_ON
        self.wait_until_idle()?;

        self.send_command(0x00)?; // PANEL_SETTING
        self.send_data(&[0x0F])?; // LUT from OTP, 400x300 BWR
        Ok(())
    }

    pub fn display_planes(&mut self, planes: &EinkPlanes) -> Result<()> {
        anyhow::ensure!(planes.black.len() == PLANE_BYTES);
        anyhow::ensure!(planes.red.len() == PLANE_BYTES);

        self.send_command(0x10)?; // DATA_START_TRANSMISSION_1 (Black)
        self.send_data(&planes.black)?;

        self.send_command(0x13)?; // DATA_START_TRANSMISSION_2 (Red)
        self.send_data(&planes.red)?;

        self.send_command(0x12)?; // DISPLAY_REFRESH
        FreeRtos::delay_ms(100);
        self.wait_until_idle()?;
        Ok(())
    }

    pub fn deep_sleep(&mut self) -> Result<()> {
        self.send_command(0x50)?; // VCOM_AND_DATA_INTERVAL_SETTING
        self.send_data(&[0xF7])?;
        self.send_command(0x02)?; // POWER_OFF
        self.wait_until_idle()?;
        self.send_command(0x07)?; // DEEP_SLEEP
        self.send_data(&[0xA5])?;
        Ok(())
    }
}
