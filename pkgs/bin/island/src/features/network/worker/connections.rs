use super::super::nm::{self, Saved, WIFI};
use super::super::runtime::Request;
use super::super::state::{AccessPoint, Activity, Joining, Security};
use super::world::World;
use crate::supervisor;
use crate::time;
use futures::channel::mpsc::UnboundedSender;
use std::time::{Duration, Instant};
use tracing::{debug, warn};
use zbus::{Connection, OwnedObjectPath, block_on};

const JOIN_TIMEOUT: Duration = Duration::from_secs(45);
const WPA2_SHORTEST: usize = 8;

/// A scan this old is redone when the panel opens.
const SCAN_STALE_MS: i64 = 30_000;
pub(super) struct Join {
    ssid: String,
    /// A connection saved for this attempt, taken back if it fails.
    saved: Option<OwnedObjectPath>,
    active: OwnedObjectPath,
    device: OwnedObjectPath,
    started: Instant,
}

impl World {
    pub(super) fn wifi_device(&self) -> Option<&nm::Device> {
        self.snapshot
            .devices
            .iter()
            .find(|device| device.kind == WIFI)
    }

    pub(super) fn saved_wifi(&self, ssid: &str) -> Option<&Saved> {
        self.saved
            .iter()
            .find(|saved| saved.ssid.as_deref() == Some(ssid))
    }

    fn access_point(&self, ssid: &str) -> Option<(OwnedObjectPath, AccessPoint)> {
        self.wifi_device()?
            .wireless
            .as_ref()?
            .access_points
            .iter()
            .filter(|(_, ap)| ap.ssid == ssid)
            .max_by_key(|(_, ap)| ap.strength)
            .cloned()
    }

    pub(super) fn follow_join(&mut self, connection: &Connection) {
        let Some(join) = &self.joining else {
            return;
        };
        let activity = block_on(nm::activity(connection, &join.active));
        match activity {
            Some(Activity::On) => {
                debug!(ssid = join.ssid, "joined");
                self.state.joining = None;
                self.joining = None;
                self.dirty = true;
            }
            Some(Activity::Connecting) if join.started.elapsed() < JOIN_TIMEOUT => {
                self.state.joining = Some(Joining {
                    ssid: join.ssid.clone(),
                    failed: None,
                });
            }
            _ => {
                let reason = block_on(nm::reason(connection, &join.device));
                let secret = reason.is_some_and(nm::password_failure);
                let failed = if secret && join.saved.is_some() {
                    "Wrong password. Try it again."
                } else {
                    "Cannot connect."
                };
                warn!(ssid = join.ssid, ?reason, "cannot join");
                if let Some(saved) = &join.saved
                    && let Err(error) = block_on(nm::forget(connection, saved))
                {
                    warn!("cannot remove the failed connection: {error}");
                }
                self.state.joining = Some(Joining {
                    ssid: join.ssid.clone(),
                    failed: Some(failed.to_owned()),
                });
                self.joining = None;
                self.dirty = true;
            }
        }
    }

    pub(super) fn handle(
        &mut self,
        connection: &Connection,
        sender: &UnboundedSender<Request>,
        request: Request,
    ) {
        debug!(?request, "network request");
        let device = self.wifi_device().map(|device| device.path.clone());
        if matches!(request, Request::Connect(_) | Request::Join(..)) {
            self.follow_join(connection);
            if let Some(unfinished) = self.joining.take()
                && let Some(saved) = unfinished.saved
                && let Err(error) = block_on(nm::forget(connection, &saved))
            {
                warn!("cannot remove the unfinished connection: {error}");
            }
            // A join that never ends gets one more look once it has had its time.
            let sender = sender.clone();
            supervisor::after(
                "island-network-join",
                JOIN_TIMEOUT + Duration::from_secs(1),
                move || {
                    let _ = sender.unbounded_send(Request::Refresh);
                },
            );
        }
        let joining = match &request {
            Request::Connect(ssid) => Some((ssid.clone(), false)),
            Request::Join(ssid, password) => {
                let short = self.access_point(ssid).is_some_and(|(_, found)| {
                    found.security == Security::Wpa2 && password.as_str().len() < WPA2_SHORTEST
                });
                Some((ssid.clone(), short))
            }
            _ => None,
        };
        let result: zbus::Result<()> = block_on(async {
            match request {
                Request::Wifi(on) => {
                    let on = on.unwrap_or(!self.snapshot.wireless_enabled);
                    nm::set_wireless(connection, on).await
                }
                Request::Scan => match &device {
                    Some(device) => {
                        let before = self
                            .wifi_device()
                            .and_then(|device| device.wireless.as_ref())
                            .map_or(0, |wireless| wireless.last_scan);
                        self.scan = Some((Instant::now(), before));
                        nm::scan(connection, device).await
                    }
                    None => Ok(()),
                },
                Request::Connect(ssid) => {
                    let Some(device) = device else { return Ok(()) };
                    self.state.joining = None;
                    if let Some(saved) = self.saved_wifi(&ssid).map(|saved| saved.path.clone()) {
                        let active = nm::activate(connection, &saved, Some(&device)).await?;
                        self.joining = Some(Join {
                            ssid,
                            saved: None,
                            active,
                            device,
                            started: Instant::now(),
                        });
                    } else if let Some((ap, found)) = self.access_point(&ssid) {
                        let (saved, active) =
                            nm::join(connection, &device, &ap, found.security, "").await?;
                        self.joining = Some(Join {
                            ssid,
                            saved: Some(saved),
                            active,
                            device,
                            started: Instant::now(),
                        });
                    }
                    Ok(())
                }
                Request::Join(ssid, password) => {
                    let Some(device) = device else { return Ok(()) };
                    let Some((ap, found)) = self.access_point(&ssid) else {
                        return Err(zbus::Error::Failure("the network is gone".to_owned()));
                    };
                    self.state.joining = Some(Joining {
                        ssid: ssid.clone(),
                        failed: None,
                    });
                    let (saved, active) =
                        nm::join(connection, &device, &ap, found.security, password.as_str())
                            .await?;
                    self.joining = Some(Join {
                        ssid,
                        saved: Some(saved),
                        active,
                        device,
                        started: Instant::now(),
                    });
                    Ok(())
                }
                Request::Disconnect => match self.wifi_device() {
                    Some(device) if device.activated => {
                        nm::deactivate(connection, &device.active.clone()).await
                    }
                    _ => Ok(()),
                },
                Request::Forget(ssid) => {
                    match self.saved_wifi(&ssid).map(|saved| saved.path.clone()) {
                        Some(saved) => nm::forget(connection, &saved).await,
                        None => Ok(()),
                    }
                }
                Request::Vpn(name, on) => {
                    let Some(saved) = self
                        .saved
                        .iter()
                        .find(|saved| saved.name == name && saved.is_vpn())
                        .map(|saved| saved.path.clone())
                    else {
                        return Ok(());
                    };
                    let active = self
                        .snapshot
                        .active
                        .iter()
                        .find(|active| active.saved == saved)
                        .map(|active| active.path.clone());
                    match (active, on.unwrap_or(true)) {
                        (Some(active), false) => nm::deactivate(connection, &active).await,
                        (Some(active), true) if on.is_none() => {
                            nm::deactivate(connection, &active).await
                        }
                        (None, true) => nm::activate(connection, &saved, None).await.map(drop),
                        _ => Ok(()),
                    }
                }
                Request::Watch
                | Request::Sample
                | Request::Count
                | Request::Refresh
                | Request::Reloaded => Ok(()),
            }
        });
        if let Err(error) = result {
            warn!("NetworkManager refused: {error}");
            if let Some((ssid, short)) = joining {
                let failed = if short {
                    "Cannot connect: the password has at least 8 characters."
                } else {
                    "Cannot connect."
                };
                self.joining = None;
                self.state.joining = Some(Joining {
                    ssid,
                    failed: Some(failed.to_owned()),
                });
            }
        }
        self.dirty = true;
    }

    /// A scan when the panel opens, unless one ran lately.
    pub(super) fn opened(&mut self, connection: &Connection, sender: &UnboundedSender<Request>) {
        self.samples = 0;
        let stale = self
            .wifi_device()
            .and_then(|device| device.wireless.as_ref())
            .is_some_and(|wireless| {
                time::now_ms() - boot_ms_to_unix(wireless.last_scan) > SCAN_STALE_MS
            });
        if stale && self.snapshot.wireless_enabled {
            self.handle(connection, sender, Request::Scan);
        }
    }
}

/// NetworkManager gives LastScan in milliseconds of CLOCK_BOOTTIME.
fn boot_ms_to_unix(boot_ms: i64) -> i64 {
    let uptime_ms =
        crate::sys::uptime().map_or(0, |up| i64::try_from(up.as_millis()).unwrap_or(i64::MAX));
    time::now_ms() - uptime_ms + boot_ms
}

#[cfg(test)]
#[path = "connections_test.rs"]
mod tests;
