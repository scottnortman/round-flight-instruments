//! A single simulator connection publishes its newest observation to the panel.
//! Gauge sessions keep independent acknowledgements and share the source clock.
use connector_runtime::{Clock, MonotonicClock};
use sim_bridge::{Capabilities, Control, ControlError, Observation, SimulatorProvider};
use simulator_link::{
    control::{Reply, Request, Status},
    measurements::{Key, Measurements},
    Lifecycle, Provider,
};
use std::{
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
    time::Instant,
};

#[derive(Clone)]
pub struct Sample {
    pub observation: Observation,
    pub aircraft: Option<Arc<str>>,
    revision: u64,
}

#[derive(Default)]
pub struct Feed {
    pub epoch: u64,
    pub active: bool,
    pub latest: Option<Sample>,
    revision: u64,
}

impl Feed {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn open(&mut self) {
        self.epoch += 1;
        self.active = true;
    }

    pub fn close(&mut self) {
        self.active = false;
        self.latest = None;
    }

    pub fn publish(&mut self, observation: Observation, aircraft: Option<&str>) {
        self.revision += 1;
        let aircraft = aircraft.map(|identity| {
            self.latest
                .as_ref()
                .and_then(|last| last.aircraft.as_ref())
                .filter(|previous| previous.as_ref() == identity)
                .cloned()
                .unwrap_or_else(|| Arc::from(identity))
        });
        self.latest = Some(Sample {
            observation,
            aircraft,
            revision: self.revision,
        });
    }
}

type Completion = Arc<Mutex<Option<(Reply, u64)>>>;

pub struct GaugeSource {
    feed: Arc<Mutex<Feed>>,
    kind: Provider,
    readings: Arc<[Key]>,
    epoch: u64,
    seen: u64,
    aircraft: Option<Arc<str>>,
    command: Option<SyncSender<ControlJob>>,
    completion: Completion,
    cancel: Arc<AtomicBool>,
}

impl GaugeSource {
    pub fn new(
        feed: Arc<Mutex<Feed>>,
        kind: Provider,
        readings: Arc<[Key]>,
        epoch: u64,
        command: Option<SyncSender<ControlJob>>,
        cancel: Arc<AtomicBool>,
    ) -> Self {
        Self {
            feed,
            kind,
            readings,
            epoch,
            seen: 0,
            aircraft: None,
            command,
            completion: Arc::default(),
            cancel,
        }
    }
}

impl SimulatorProvider for GaugeSource {
    fn kind(&self) -> Provider {
        self.kind
    }

    fn capabilities(&self) -> Capabilities<'_> {
        Capabilities {
            readings: &self.readings,
            controls: if self.command.is_some() {
                &[(Control::SetBarometer, 0)]
            } else {
                &[]
            },
        }
    }

    fn aircraft_identity(&self) -> Option<&str> {
        self.aircraft.as_deref()
    }

    fn poll(&mut self, now_ms: u64) -> Option<Observation> {
        let feed = self.feed.lock().unwrap();
        if !feed.active || feed.epoch != self.epoch {
            return Some(Observation {
                at_ms: now_ms,
                state: Lifecycle::Disconnected,
                measurements: Measurements::new(),
            });
        }
        let sample = feed.latest.as_ref().filter(|s| s.revision > self.seen)?;
        // The provider may have published after Session captured its current
        // time. Session reads the shared clock again when encoding the frame.
        self.seen = sample.revision;
        self.aircraft = sample.aircraft.clone();
        Some(sample.observation)
    }

    fn enable_controls(&mut self, _: u64) -> Result<(), ControlError> {
        self.command
            .as_ref()
            .map(|_| ())
            .ok_or(ControlError::Unsupported)
    }

    fn control_before(
        &mut self,
        request: Request,
        queued_ms: u64,
        deadline: Instant,
    ) -> Result<Reply, ControlError> {
        let command = self.command.as_ref().ok_or(ControlError::Unsupported)?;
        let (response, decision) = mpsc::sync_channel(1);
        let wait = deadline
            .checked_duration_since(Instant::now())
            .ok_or(ControlError::Invalid)?;
        command
            .try_send(ControlJob {
                epoch: self.epoch,
                request,
                queued_ms,
                deadline,
                response,
                completion: self.completion.clone(),
                cancel: self.cancel.clone(),
            })
            .map_err(|_| ControlError::Invalid)?;
        decision
            .recv_timeout(wait)
            .map_err(|_| ControlError::Invalid)?
    }

    fn control_status(&self) -> Option<Reply> {
        let (mut reply, revision) = (*self.completion.lock().unwrap())?;
        if reply.status == Status::Confirmed && self.seen < revision {
            reply.status = Status::Sent;
        }
        Some(reply)
    }
}

pub struct ControlJob {
    epoch: u64,
    request: Request,
    queued_ms: u64,
    deadline: Instant,
    response: SyncSender<Result<Reply, ControlError>>,
    completion: Completion,
    cancel: Arc<AtomicBool>,
}

struct Pending {
    provider_id: u64,
    request: Request,
    completion: Completion,
}

/// One MSFS write at a time. Request IDs are local to each gauge, so map them
/// to monotonically increasing IDs on the shared simulator connection.
pub struct Controls {
    session: u64,
    next_id: u64,
    pending: Option<Pending>,
    inbox: Receiver<ControlJob>,
    enabled: bool,
}

impl Controls {
    pub fn new(session: u64, inbox: Receiver<ControlJob>, enabled: bool) -> Self {
        Self {
            session,
            next_id: 0,
            pending: None,
            inbox,
            enabled,
        }
    }

    pub fn open(&self, provider: &mut dyn SimulatorProvider) -> io::Result<()> {
        if self.enabled {
            provider
                .enable_controls(self.session)
                .map_err(|_| io::Error::other("Simulator refused panel writeback"))?;
            if !provider
                .capabilities()
                .controls
                .contains(&(Control::SetBarometer, 0))
            {
                return Err(io::Error::other(
                    "Simulator lacks enabled barometer writeback",
                ));
            }
        }
        Ok(())
    }

    pub fn close(&mut self) {
        self.pending = None;
    }

    pub fn update(
        &mut self,
        provider: &mut dyn SimulatorProvider,
        epoch: u64,
        observation_revision: u64,
        clock: &MonotonicClock,
    ) {
        if let (Some(pending), Some(reply)) = (&self.pending, provider.control_status()) {
            if reply.session == self.session
                && reply.id == pending.provider_id
                && reply.status != Status::Sent
            {
                *pending.completion.lock().unwrap() = Some((
                    Reply {
                        session: pending.request.session,
                        id: pending.request.id,
                        status: reply.status,
                    },
                    observation_revision,
                ));
                self.pending = None;
            }
        }

        while let Ok(job) = self.inbox.try_recv() {
            let result = self.dispatch(provider, epoch, clock.now_ms(), &job);
            let _ = job.response.try_send(result);
        }
    }

    pub fn reject_queued(&mut self) {
        while let Ok(job) = self.inbox.try_recv() {
            let _ = job.response.try_send(Err(ControlError::Invalid));
        }
    }

    fn dispatch(
        &mut self,
        provider: &mut dyn SimulatorProvider,
        epoch: u64,
        now_ms: u64,
        job: &ControlJob,
    ) -> Result<Reply, ControlError> {
        if !self.enabled
            || self.pending.is_some()
            || job.epoch != epoch
            || job.cancel.load(Ordering::Acquire)
            || Instant::now() >= job.deadline
        {
            return Err(ControlError::Invalid);
        }
        self.next_id = self.next_id.checked_add(1).ok_or(ControlError::Invalid)?;
        let elapsed = now_ms.saturating_sub(job.queued_ms);
        let request = Request {
            session: self.session,
            id: self.next_id,
            age_ms: job
                .request
                .age_ms
                .saturating_add(elapsed.min(u32::MAX.into()) as u32),
            ..job.request
        };
        request.validate().map_err(|_| ControlError::Invalid)?;
        let reply = provider.control_before(request, now_ms, job.deadline)?;
        if reply.session != request.session
            || reply.id != request.id
            || !matches!(reply.status, Status::Sent | Status::Rejected)
        {
            return Err(ControlError::Invalid);
        }
        let reply = Reply {
            session: job.request.session,
            id: job.request.id,
            status: reply.status,
        };
        if reply.status == Status::Sent {
            *job.completion.lock().unwrap() = Some((reply, 0));
            self.pending = Some(Pending {
                provider_id: request.id,
                request: job.request,
                completion: job.completion.clone(),
            });
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_bridge::SIX_PACK_READINGS;
    use std::time::Duration;

    #[derive(Default)]
    struct Msfs {
        session: Option<u64>,
        writes: Vec<Request>,
        response: Option<Reply>,
    }

    impl SimulatorProvider for Msfs {
        fn kind(&self) -> Provider {
            Provider::Msfs2020
        }
        fn capabilities(&self) -> Capabilities<'_> {
            Capabilities {
                readings: SIX_PACK_READINGS,
                controls: if self.session.is_some() {
                    &[(Control::SetBarometer, 0)]
                } else {
                    &[]
                },
            }
        }
        fn poll(&mut self, _: u64) -> Option<Observation> {
            None
        }
        fn enable_controls(&mut self, session: u64) -> Result<(), ControlError> {
            assert!(self.session.replace(session).is_none());
            Ok(())
        }
        fn control(&mut self, request: Request, _: u64) -> Result<Reply, ControlError> {
            assert_eq!(Some(request.session), self.session);
            assert!(self.writes.last().is_none_or(|r| r.id < request.id));
            self.writes.push(request);
            let reply = Reply {
                session: request.session,
                id: request.id,
                status: Status::Sent,
            };
            self.response = Some(reply);
            Ok(reply)
        }
        fn control_status(&self) -> Option<Reply> {
            self.response
        }
    }

    fn sample(at_ms: u64) -> Observation {
        Observation {
            at_ms,
            state: Lifecycle::Running,
            measurements: Measurements::new(),
        }
    }

    #[test]
    fn writeback_is_serialized_and_only_confirmed_after_fresh_telemetry() {
        let feed = Arc::new(Mutex::new(Feed::default()));
        feed.lock().unwrap().open();
        let (tx, rx) = mpsc::sync_channel(2);
        let mut first = GaugeSource::new(
            feed.clone(),
            Provider::Msfs2020,
            Arc::from(SIX_PACK_READINGS),
            1,
            Some(tx.clone()),
            Arc::default(),
        );
        let second = GaugeSource::new(
            feed.clone(),
            Provider::Msfs2020,
            Arc::from(SIX_PACK_READINGS),
            1,
            Some(tx.clone()),
            Arc::default(),
        );
        let mut owner = Controls::new(100, rx, true);
        let mut msfs = Msfs::default();
        owner.open(&mut msfs).unwrap();
        let clock = MonotonicClock::default();
        let queue = |client: &GaugeSource, session, epoch, deadline| {
            let (response, decision) = mpsc::sync_channel(1);
            tx.try_send(ControlJob {
                epoch,
                request: Request {
                    session,
                    id: 1,
                    channel: 0,
                    cents: 3012,
                    age_ms: 0,
                },
                queued_ms: clock.now_ms(),
                deadline,
                response,
                completion: client.completion.clone(),
                cancel: client.cancel.clone(),
            })
            .ok()
            .unwrap();
            decision
        };
        let deadline = || Instant::now() + Duration::from_secs(1);
        let one = queue(&first, 101, 1, deadline());
        let simultaneous = queue(&second, 102, 1, deadline());
        owner.update(&mut msfs, 1, 0, &clock);
        assert_eq!(
            one.recv().unwrap(),
            Ok(Reply {
                session: 101,
                id: 1,
                status: Status::Sent
            })
        );
        assert_eq!(simultaneous.recv().unwrap(), Err(ControlError::Invalid));

        feed.lock().unwrap().publish(sample(1), Some("C152"));
        feed.lock().unwrap().publish(sample(2), Some("C152"));
        msfs.response.as_mut().unwrap().status = Status::Confirmed;
        let two = queue(&second, 102, 1, deadline());
        owner.update(&mut msfs, 1, 2, &clock);
        assert_eq!(
            two.recv().unwrap(),
            Ok(Reply {
                session: 102,
                id: 1,
                status: Status::Sent
            })
        );
        assert_eq!(
            msfs.writes
                .iter()
                .map(|request| request.id)
                .collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(first.control_status().unwrap().status, Status::Sent);
        assert_eq!(first.poll(5).unwrap().at_ms, 2);
        assert!(first.poll(5).is_none());
        assert_eq!(
            first.control_status().unwrap(),
            Reply {
                session: 101,
                id: 1,
                status: Status::Confirmed
            }
        );

        msfs.response.as_mut().unwrap().status = Status::Timeout;
        let previous_epoch = queue(&second, 102, 1, deadline());
        let expired = queue(&second, 102, 2, Instant::now());
        owner.update(&mut msfs, 2, 2, &clock);
        assert_eq!(previous_epoch.recv().unwrap(), Err(ControlError::Invalid));
        assert_eq!(expired.recv().unwrap(), Err(ControlError::Invalid));
        assert_eq!(msfs.writes.len(), 2);
    }
}
