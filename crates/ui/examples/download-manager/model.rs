//! Fictional download task model and deterministic 1 Hz progress simulation.

use ironside_widget::TableRowData;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Downloading,
    Queued,
    Paused,
    Done,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Downloading => "下载中",
            Self::Queued => "排队",
            Self::Paused => "已暂停",
            Self::Done => "已完成",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Download {
    pub id: u32,
    pub name: String,
    pub category: &'static str,
    pub dir: String,
    pub total_mb: f64,
    pub done_mb: f64,
    pub speed_mbps: f64,
    pub status: Status,
}

const CATEGORIES: [&str; 4] = ["软件", "视频", "文档", "其他"];

pub fn category_label(value: &str) -> &'static str {
    match value {
        "software" => CATEGORIES[0],
        "video" => CATEGORIES[1],
        "document" => CATEGORIES[2],
        _ => CATEGORIES[3],
    }
}

/// Small deterministic hash so the fictional data set is stable across runs.
fn mix(id: u32, salt: u32) -> u32 {
    let mut x = id
        .wrapping_mul(2_654_435_761)
        .wrapping_add(salt.wrapping_mul(40_503));
    x ^= x >> 15;
    x = x.wrapping_mul(2_246_822_519);
    x ^ (x >> 13)
}

impl Download {
    pub fn sample(id: u32, dir: &str) -> Self {
        let total_mb = 50.0 + f64::from(mix(id, 1) % 1950);
        let (status, done_fraction) = match mix(id, 2) % 10 {
            0..=3 => (Status::Downloading, f64::from(mix(id, 3) % 90) / 100.0),
            4..=5 => (Status::Queued, 0.0),
            6..=7 => (Status::Paused, f64::from(mix(id, 3) % 70) / 100.0),
            _ => (Status::Done, 1.0),
        };
        Self {
            id,
            name: format!("sample-file-{id:04}.bin"),
            category: CATEGORIES[(mix(id, 4) % 4) as usize],
            dir: dir.to_string(),
            total_mb,
            done_mb: total_mb * done_fraction,
            speed_mbps: 0.0,
            status,
        }
    }

    pub fn fraction(&self) -> f64 {
        if self.total_mb <= 0.0 {
            1.0
        } else {
            (self.done_mb / self.total_mb).clamp(0.0, 1.0)
        }
    }

    /// Advances the simulation by one second.
    pub fn tick(&mut self, tick: u64, limit_mbps: f64) {
        match self.status {
            Status::Downloading => {
                let base = 0.5 + f64::from(mix(self.id, 5) % 70) / 10.0;
                let wave = 0.6 + 0.8 * (((tick + u64::from(self.id)) % 7) as f64 / 6.0);
                let mut speed = base * wave;
                if limit_mbps > 0.0 {
                    speed = speed.min(limit_mbps);
                }
                self.speed_mbps = speed;
                self.done_mb += speed;
                if self.done_mb >= self.total_mb {
                    self.done_mb = self.total_mb;
                    self.speed_mbps = 0.0;
                    self.status = Status::Done;
                }
            }
            _ => self.speed_mbps = 0.0,
        }
    }

    pub fn to_row(&self) -> TableRowData {
        TableRowData::new(
            self.id.to_string(),
            vec![
                self.name.clone(),
                self.category.to_string(),
                self.status.label().to_string(),
                format!("{:5.1}%", self.fraction() * 100.0),
                format!("{:6.2} MB/s", self.speed_mbps),
                format!("{:7.1} MB", self.total_mb),
            ],
        )
    }
}
