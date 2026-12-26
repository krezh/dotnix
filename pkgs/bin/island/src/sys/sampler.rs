use std::{
    collections::HashMap,
    env, fs,
    path::PathBuf,
    time::{Duration, Instant},
};

use super::{
    cpu::{self, cpu_ghz, cpu_model, update_cores},
    disks::{Mount, drives, mounts, read_disks, statvfs},
    gpu::{self, discrete_gpu, gpu_name},
    memory,
    network::read_net,
    power::{self, power_sources, power_stats},
    processes::process_ticks,
    sensors::{Probe, first_dir, hwmon_temp, read_temp, sensors, temp_input},
    sources::{HISTORY, generation, os_name, push, rate, read_text, uptime},
    stats::{Gpu, Info, Partition, Process, Sensor, SysStats},
};

/// Clock ticks per second for /proc/<pid>/stat times; 100 on every Linux target island runs on.
const TICKS: f64 = 100.0;

const TOP_PROCESSES: usize = 5;

/// Every process is read at most this often, rather than at each reading.
const PROCESSES_EVERY: Duration = Duration::from_secs(3);
const STORAGE_EVERY: Duration = Duration::from_secs(60);

pub struct Sampler {
    pub(super) stats: SysStats,
    prev_cpu: Option<(u64, u64)>,
    prev_cores: Vec<(u64, u64)>,
    prev_net: Option<(u64, u64, Instant)>,
    prev_disk: Option<(u64, u64, Instant)>,
    prev_processes: HashMap<u32, u64>,
    prev_process_at: Option<Instant>,
    /// Program names by pid and start time, so each process's `exe` is read once.
    programs: HashMap<(u32, u64), String>,
    cpu_temp: Option<PathBuf>,
    gpu: Option<PathBuf>,
    gpu_hwmon: Option<PathBuf>,
    gpu_temp: Option<PathBuf>,
    storage_temp: Option<PathBuf>,
    storage_read: Option<(Instant, f32)>,
    sensors: Vec<Probe>,
    power: Vec<Probe>,
    mounts: Vec<Mount>,
    disks: Vec<String>,
}

/// The devices, mounts and sensors there are, found again when they change.
struct Found {
    gpu: Option<PathBuf>,
    gpu_hwmon: Option<PathBuf>,
    gpu_label: String,
    gpu_temp: Option<PathBuf>,
    cpu_temp: Option<PathBuf>,
    storage_temp: Option<PathBuf>,
    sensors: Vec<Probe>,
    power: Vec<Probe>,
    mounts: Vec<Mount>,
    disks: Vec<String>,
}

impl Found {
    fn look() -> Self {
        let gpu = discrete_gpu();
        let gpu_hwmon = gpu
            .as_deref()
            .and_then(|device| first_dir(&device.join("hwmon")));
        let sensors = sensors(gpu_hwmon.as_deref());
        Self {
            gpu_label: gpu.as_deref().map_or_else(String::new, gpu_name),
            gpu_temp: gpu_hwmon.as_deref().and_then(|dir| temp_input(dir, "edge")),
            cpu_temp: hwmon_temp("k10temp", "Tctl")
                .or_else(|| hwmon_temp("coretemp", "Package id 0")),
            storage_temp: sensors
                .iter()
                .find(|probe| probe.label.starts_with("NVMe"))
                .map(|probe| probe.path.clone()),
            power: power_sources(gpu_hwmon.as_deref()),
            mounts: mounts(),
            disks: drives(&[]).into_iter().map(|drive| drive.name).collect(),
            sensors,
            gpu_hwmon,
            gpu,
        }
    }
}

impl Default for Sampler {
    fn default() -> Self {
        let found = Found::look();
        let power_stats = power_stats(&found.power, &mut Vec::new());
        let Found {
            gpu,
            gpu_hwmon,
            gpu_label,
            gpu_temp,
            cpu_temp,
            storage_temp,
            sensors,
            power,
            mounts,
            disks,
        } = found;
        Self {
            stats: SysStats {
                info: Info {
                    hostname: read_text("/proc/sys/kernel/hostname"),
                    cpu: cpu_model(),
                    gpu: gpu_label,
                    os: os_name(),
                    kernel: read_text("/proc/sys/kernel/osrelease"),
                    session: env::var("XDG_CURRENT_DESKTOP")
                        .ok()
                        .and_then(|desktops| desktops.split(':').next().map(str::to_owned))
                        .filter(|desktop| !desktop.is_empty())
                        .unwrap_or_else(|| "Wayland".to_owned()),
                    generation: generation(),
                },
                threads: std::thread::available_parallelism().map_or(0, usize::from),
                gpu: gpu.as_ref().map(|_| Gpu::default()),
                cpu_history: Vec::with_capacity(HISTORY),
                gpu_history: Vec::with_capacity(HISTORY),
                rx_history: Vec::with_capacity(HISTORY),
                tx_history: Vec::with_capacity(HISTORY),
                read_history: Vec::with_capacity(HISTORY),
                write_history: Vec::with_capacity(HISTORY),
                cpu_temp_history: Vec::with_capacity(HISTORY),
                gpu_temp_history: Vec::with_capacity(HISTORY),
                storage_temp_history: Vec::with_capacity(HISTORY),
                mem_history: Vec::with_capacity(HISTORY),
                power: power_stats,
                ..SysStats::default()
            },
            prev_cpu: None,
            prev_cores: Vec::new(),
            prev_net: None,
            prev_disk: None,
            prev_processes: HashMap::new(),
            prev_process_at: None,
            programs: HashMap::new(),
            cpu_temp,
            gpu_temp,
            power,
            gpu_hwmon,
            gpu,
            storage_temp,
            storage_read: None,
            sensors,
            disks,
            mounts,
        }
    }
}

impl Sampler {
    /// Finds the devices, mounts and sensors again, after something was plugged, mounted or
    /// renumbered; the histories of those still there are kept.
    pub(super) fn rediscover(&mut self) {
        let found = Found::look();
        self.stats.power = power_stats(&found.power, &mut self.stats.power);
        if found.disks != self.disks {
            self.prev_disk = None;
        }
        if found.gpu != self.gpu {
            self.stats.gpu = found.gpu.as_ref().map(|_| Gpu::default());
            self.stats.gpu_history.clear();
            self.stats.gpu_temp_history.clear();
        }
        self.stats.info.gpu = found.gpu_label;
        self.gpu = found.gpu;
        self.gpu_hwmon = found.gpu_hwmon;
        self.gpu_temp = found.gpu_temp;
        self.cpu_temp = found.cpu_temp;
        self.storage_temp = found.storage_temp;
        self.storage_read = None;
        self.sensors = found.sensors;
        self.power = found.power;
        self.mounts = found.mounts;
        self.disks = found.disks;
    }

    /// Measures each program's CPU share since the last scan, and makes this the next one's base.
    /// `None` on the first scan, which has nothing to measure from.
    pub(super) fn scan_processes(&mut self) -> (Option<Vec<Process>>, usize) {
        let now = Instant::now();
        let threads = self.stats.threads.max(1);
        let (ticks, count) = process_ticks(&mut self.programs);
        let top = self.prev_process_at.map(|at| {
            let seconds = now.duration_since(at).as_secs_f64().max(f64::EPSILON);
            let mut by_name: HashMap<&str, u64> = HashMap::new();
            for (pid, (name, used)) in &ticks {
                let before = self.prev_processes.get(pid).copied().unwrap_or(*used);
                *by_name.entry(name.as_str()).or_default() += used.saturating_sub(before);
            }
            let mut top: Vec<Process> = by_name
                .into_iter()
                .filter(|(_, delta)| *delta > 0)
                .map(|(name, delta)| Process {
                    name: name.to_owned(),
                    cpu: (delta as f64 / TICKS / seconds / threads as f64) as f32,
                })
                .collect();
            top.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
            top.truncate(TOP_PROCESSES);
            top
        });
        self.prev_processes = ticks
            .into_iter()
            .map(|(pid, (_, used))| (pid, used))
            .collect();
        self.prev_process_at = Some(now);
        (top, count)
    }

    pub(super) fn read_processes(&mut self) {
        let (processes, process_count) = self.scan_processes();
        if let Some(processes) = processes {
            self.stats.processes = processes;
        }
        self.stats.process_count = process_count;
    }

    pub(super) fn look(&mut self) {
        let partitions: Vec<Partition> = self
            .mounts
            .iter()
            .filter_map(|mount| {
                let (used, total) = statvfs(&mount.mount)?;
                Some(Partition {
                    mount: mount.mount.clone(),
                    device: mount.device.clone(),
                    used,
                    total,
                })
            })
            .collect();
        let due = self.stats.processes.is_empty()
            || self
                .prev_process_at
                .is_none_or(|at| at.elapsed() >= PROCESSES_EVERY);
        if due {
            self.read_processes();
        }
        self.stats.cpu_ghz = cpu_ghz();
        self.stats.drives = drives(&partitions);
        self.stats.partitions = partitions;
        self.stats.sensors = self
            .sensors
            .iter()
            .filter_map(|probe| {
                Some(Sensor {
                    label: probe.label.clone(),
                    celsius: read_temp(&probe.path)?,
                })
            })
            .collect();
    }

    /// Point-in-time readings that have no history chart, taken only when the panel is open.
    pub(super) fn read_instant(&mut self) {
        if let Ok(stat) = fs::read_to_string("/proc/stat") {
            update_cores(&mut self.stats, &mut self.prev_cores, stat.lines().skip(1));
        }
        if let Ok(meminfo) = fs::read_to_string("/proc/meminfo") {
            memory::update(&mut self.stats, &meminfo, true);
        }
        gpu::instant(
            &mut self.stats,
            self.gpu.as_deref(),
            self.gpu_hwmon.as_deref(),
        );
        self.update_load_and_uptime();
    }

    fn update_load_and_uptime(&mut self) {
        if let Ok(loadavg) = fs::read_to_string("/proc/loadavg") {
            for (slot, value) in self.stats.load.iter_mut().zip(loadavg.split_whitespace()) {
                *slot = value.parse().unwrap_or(0.0);
            }
        }
        if let Some(up) = uptime() {
            self.stats.uptime_secs = up.as_secs();
        }
    }

    /// Updates the history charts, and when `watched` also reads what only the open panel shows.
    pub fn sample(&mut self, watched: bool) {
        let now = Instant::now();

        cpu::sample(
            &mut self.stats,
            &mut self.prev_cpu,
            &mut self.prev_cores,
            self.cpu_temp.as_deref(),
            watched,
        );
        power::sample(&self.power, &mut self.stats.power);
        gpu::sample(
            &mut self.stats,
            self.gpu.as_deref(),
            self.gpu_hwmon.as_deref(),
            self.gpu_temp.as_deref(),
            watched,
        );
        memory::sample(&mut self.stats, watched);

        if let Some((rx, tx)) = read_net() {
            let sample = (rx, tx, now);
            if let Some((rx_rate, tx_rate)) = rate(sample, self.prev_net) {
                self.stats.rx_rate = rx_rate;
                self.stats.tx_rate = tx_rate;
                push(&mut self.stats.rx_history, rx_rate as f32);
                push(&mut self.stats.tx_history, tx_rate as f32);
            }
            self.prev_net = Some(sample);
        }
        if let Some((read, written)) = read_disks(&self.disks) {
            let sample = (read, written, now);
            if let Some((read_rate, write_rate)) = rate(sample, self.prev_disk) {
                self.stats.read_rate = read_rate;
                self.stats.write_rate = write_rate;
                push(&mut self.stats.read_history, read_rate as f32);
                push(&mut self.stats.write_history, write_rate as f32);
            }
            self.prev_disk = Some(sample);
        }

        let due = watched
            || self
                .storage_read
                .is_none_or(|(at, _)| now.duration_since(at) >= STORAGE_EVERY);
        if due {
            self.storage_read = self
                .storage_temp
                .as_deref()
                .and_then(read_temp)
                .map(|temp| (now, temp));
        }
        if let Some((_, temp)) = self.storage_read {
            push(&mut self.stats.storage_temp_history, temp);
        }

        if watched {
            self.look();
            self.update_load_and_uptime();
        }
    }
}
