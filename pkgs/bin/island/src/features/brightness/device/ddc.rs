use super::{
    connector::{Connector, EDID_BLOCK, connector_for, model_name},
    i2c::{I2cMsg, transfer},
    screen::{Output, Screen},
};
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::Path,
    thread,
    time::{Duration, Instant},
};
use tracing::warn;
const BRIGHTNESS: u8 = 0x10;

/// The pause DDC/CI wants between commands.
const COMMAND_GAP: Duration = Duration::from_millis(50);

const I2C_ADDR_EDID: u16 = 0x50;
const I2C_ADDR_DDC: u16 = 0x37;

pub(super) struct Monitor {
    display: DdcDevice,
    maximum: u16,
}

impl Monitor {
    pub(super) fn read(&mut self, name: &str) -> Option<f32> {
        let Self { display, maximum } = self;
        match display.get_brightness() {
            Some((value, _)) => Some(f32::from(value) / f32::from(*maximum)),
            None => {
                warn!(screen = %name, "cannot read the brightness over DDC/CI");
                None
            }
        }
    }
    pub(super) fn write(&mut self, name: &str, level: f32) -> Option<f32> {
        let Self { display, maximum } = self;
        let target = (level.clamp(0.0, 1.0) * f32::from(*maximum)).round() as u16;
        match display.set_brightness(target) {
            Some(()) => Some(level),
            None => {
                warn!(screen = %name, "cannot set the brightness over DDC/CI");
                None
            }
        }
    }
}

pub(super) fn find(connectors: &[Connector]) -> Vec<Screen> {
    let Ok(entries) = fs::read_dir("/sys/class/i2c-dev") else {
        return Vec::new();
    };
    let mut taken = Vec::new();
    entries
        .flatten()
        .filter_map(|entry| {
            let name = fs::read_to_string(entry.path().join("name")).unwrap_or_default();
            let skip_patterns = ["SMBus", "soc:i2cdsi", "smu", "SMU", "mac-io", "u4"];
            if skip_patterns.iter().any(|p| name.contains(p)) {
                return None;
            }
            let dev_path = Path::new("/dev").join(entry.file_name());
            let file = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&dev_path)
                .ok()?;
            let id = file.metadata().map_or(0, |meta| meta.rdev()).to_string();
            let mut display = DdcDevice::new(file);
            let edid = display.read_edid()?;
            let maximum = match display.get_brightness() {
                Some((_, max)) if max > 0 => max,
                Some(_) => return None,
                None => {
                    warn!(monitor = %id, "monitor does not report its brightness over DDC/CI");
                    return None;
                }
            };
            let adapter = entry.file_name().to_string_lossy().into_owned();
            let name = match connector_for(connectors, &adapter, &edid, &taken) {
                Some(name) => {
                    taken.push(name.clone());
                    name
                }
                None => id,
            };
            Some(Screen {
                name,
                model: model_name(&edid).unwrap_or_default(),
                output: Output::Ddc(Monitor { display, maximum }),
            })
        })
        .collect()
}

struct DdcDevice {
    file: fs::File,
    last_command: Option<Instant>,
}

impl DdcDevice {
    fn new(file: fs::File) -> Self {
        Self {
            file,
            last_command: None,
        }
    }

    fn wait_before_command(&mut self) {
        if let Some(rest) = self
            .last_command
            .and_then(|last| COMMAND_GAP.checked_sub(last.elapsed()))
        {
            thread::sleep(rest);
        }
    }

    /// The base block and, when the monitor has one, the first extension block.
    fn read_edid(&mut self) -> Option<[u8; 2 * EDID_BLOCK]> {
        let mut edid = [0; 2 * EDID_BLOCK];
        let (base, extension) = edid.split_at_mut(EDID_BLOCK);
        self.transfer_edid(0, base)?;
        if base[..8] != [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00] {
            return None;
        }
        if base[126] > 0 {
            let _ = self.transfer_edid(EDID_BLOCK as u8, extension);
        }
        Some(edid)
    }

    fn transfer_edid(&self, offset: u8, buf: &mut [u8]) -> Option<()> {
        let mut reg = [offset];
        transfer(
            &self.file,
            [
                I2cMsg::write(I2C_ADDR_EDID, &mut reg)?,
                I2cMsg::read(I2C_ADDR_EDID, buf)?,
            ],
        )
    }

    fn get_brightness(&mut self) -> Option<(u16, u16)> {
        self.wait_before_command();
        let mut cmd = [0x51, 0x82, 0x01, BRIGHTNESS, 0xAC];
        self.last_command = Some(Instant::now());
        transfer(&self.file, [I2cMsg::write(I2C_ADDR_DDC, &mut cmd)?])?;
        thread::sleep(Duration::from_millis(40));
        self.last_command = Some(Instant::now());
        let mut resp = [0u8; 11];
        transfer(&self.file, [I2cMsg::read(I2C_ADDR_DDC, &mut resp)?])?;
        self.last_command = Some(Instant::now());
        if resp[2] != 0x02 || resp[3] != 0x00 || resp[4] != BRIGHTNESS {
            return None;
        }
        let chk = resp[1..10].iter().fold(0x6F ^ 0x51, |acc, &b| acc ^ b);
        if resp[10] != chk {
            return None;
        }
        let max = u16::from_be_bytes([resp[6], resp[7]]);
        let cur = u16::from_be_bytes([resp[8], resp[9]]);
        Some((cur, max))
    }

    fn set_brightness(&mut self, value: u16) -> Option<()> {
        self.wait_before_command();
        let [hi, lo] = value.to_be_bytes();
        let chk = 0x6E ^ 0x51 ^ 0x84 ^ 0x03 ^ BRIGHTNESS ^ hi ^ lo;
        let mut cmd = [0x51, 0x84, 0x03, BRIGHTNESS, hi, lo, chk];
        let res = transfer(&self.file, [I2cMsg::write(I2C_ADDR_DDC, &mut cmd)?]);
        self.last_command = Some(Instant::now());
        res
    }
}
