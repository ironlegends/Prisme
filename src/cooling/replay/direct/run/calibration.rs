//! Desktop holds a temporary request open. Only the installed owner selects
//! the steps, checks the samples and writes completed tables after handback.
use super::super::{
    Frame,
    sweep::{Failure, Scan, Table},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::Path,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_TEMPORARY, FILE_FLAG_DELETE_ON_CLOSE,
};

const REQUEST: &str = "etalonnage-en-cours.json";
pub(super) const RESULTS: &str = "etalonnage-v1.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    pub pid: u32,
    pub tick: u64,
    pub sent: u64,
    #[serde(default)]
    pub save: bool,
    pub channel: usize, // 0..5 for one channel, 6 for all.
}
impl Request {
    pub fn begin(self, dir: &Path) -> Result<File, ()> {
        let path = dir.join(REQUEST);
        let _held = crate::local_file::check(&path, ".json")?;
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .custom_flags(FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_DELETE_ON_CLOSE)
            .open(path)
            .map_err(|_| ())?;
        file.write_all(&serde_json::to_vec(&self).map_err(|_| ())?)
            .map_err(|_| ())?;
        Ok(file)
    }
    pub(super) fn read(dir: &Path) -> Option<Self> {
        let bytes = crate::local_file::read(&dir.join(REQUEST), ".json", 192).ok()?;
        serde_json::from_slice(&bytes).ok()
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct Calibration {
    pub request: Option<Request>,
    pub active: Option<usize>,
    pub failure: Option<Failure>,
    pub tables: [Option<Table>; 6],
    pub restarting: bool,
    pub partial: Table,
}

#[derive(Default)]
pub(super) struct Session {
    pub state: Calibration,
    scan: Option<Scan>,
    last: u64,
    ready: Option<(usize, Table)>,
}
impl Session {
    pub fn load(dir: &Path) -> Self {
        let mut run = Self::default();
        if let Ok(data) = crate::local_file::read(&dir.join(RESULTS), ".json", 8192)
            && let Ok(saved) = serde_json::from_slice(&data)
        {
            run.state.tables = saved;
        }
        run
    }
    pub fn abort(&mut self, reason: Failure) {
        if self.state.active.take().is_some() {
            self.state.failure = Some(reason);
            self.state.restarting = false;
            self.state.partial = Table::default();
            self.scan = None;
            self.ready = None;
        }
    }
    pub fn plan(
        &mut self,
        order: Option<Request>,
        tick: u64,
        now: u64,
        stalled: bool,
        s: Frame,
        target: &mut [u8; 6],
    ) -> Option<usize> {
        if self.state.active.is_some() && now.checked_sub(self.last).is_none_or(|delta| delta > 3) {
            self.abort(Failure::Sensor);
            return None;
        }
        self.last = now;
        if self.state.active.is_some() && order != self.state.request {
            self.abort(Failure::Cancelled);
            return None;
        }
        if self.state.active.is_none() {
            let req = order?;
            if req.pid != std::process::id()
                || now == 0
                || now.checked_sub(req.sent)? > 4
                || req.channel > 6
                || tick.checked_sub(req.tick)? > 4
                || self.state.request.is_some_and(|last| req.tick <= last.tick)
            {
                return None;
            }
            let i = req.channel % 6;
            self.state.request = Some(req);
            self.state.failure = None;
            self.state.active = Some(i);
            self.scan = Some(Scan::new(i));
        }
        if stalled {
            self.abort(Failure::Rotation);
            return None;
        }
        let scan = self.scan.as_mut()?;
        let i = scan.index;
        match scan.step(s) {
            Ok(Some(pct)) => {
                target[i] = pct;
                self.state.restarting = scan.table.stop.is_some();
                self.state.partial.clone_from(&scan.table);
                Some(i)
            }
            Ok(None) => {
                self.ready = Some((i, std::mem::take(&mut scan.table)));
                None
            }
            Err(reason) => {
                self.abort(reason);
                None
            }
        }
    }
    pub fn confirm(&mut self, dir: &Path, readback: Frame) {
        if let Err(reason) = Scan::ready(readback) {
            self.abort(reason);
            return;
        }
        let Some((i, table)) = self.ready.take() else {
            return;
        };
        // An unsaved trial discards the measurements at handback. Never replace
        // the existing table in memory or on disk, even temporarily.
        if self.state.request.is_some_and(|r| r.save) {
            let mut saved = self.state.tables.clone();
            saved[i] = Some(table);
            if !serde_json::to_vec(&saved)
                .is_ok_and(|data| crate::studio::safe_write(dir, RESULTS, &data).is_ok())
            {
                self.abort(Failure::Save);
                return;
            }
            self.state.tables = saved;
        }
        self.state.partial = Table::default();
        self.state.restarting = false;
        let next = self.state.request.is_some_and(|r| r.channel == 6) && i < 5;
        self.state.active = next.then_some(i + 1);
        self.scan = self.state.active.map(Scan::new);
    }
}
