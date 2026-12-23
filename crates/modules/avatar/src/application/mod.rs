//! Interactions' use cases: saving them, and running them one at a time on VTuber Plus through a [`Link`] the Host
//! hands in.

use std::{
    collections::VecDeque,
    future::Future,
    sync::{Arc, Mutex},
};

use tokio::{sync::Notify, task::AbortHandle};

use crate::domain::{self, Face, Interaction, Planned, Step, Trigger};

/// Runs waiting to start, at most; more are dropped.
const QUEUE: usize = 20;
/// The queue key of a test from the dialog of an interaction not saved yet.
pub const DRAFT: &str = "draft";

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct RepositoryError(pub String);

pub trait InteractionRepository: Send + Sync + 'static {
    /// Oldest first.
    fn list(&self) -> impl Future<Output = Result<Vec<Interaction>, RepositoryError>> + Send;
    fn insert(&self, i: &Interaction) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Changes the name, steps and triggers; `false` when there is no such interaction.
    fn update(&self, i: &Interaction)
    -> impl Future<Output = Result<bool, RepositoryError>> + Send;
    /// Runs `edit` on every interaction's triggers and keeps what it changed (when it says so), all read and written in
    /// one transaction; names and steps stay. Whether any changed.
    fn edit_triggers(
        &self,
        edit: impl FnMut(&mut Vec<Trigger>) -> bool + Send,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;
    /// `false` when there is no such interaction.
    fn delete(&self, id: &str) -> impl Future<Output = Result<bool, RepositoryError>> + Send;
}

/// Why VTuber Plus did not take a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkError {
    NotConnected,
    /// Too many commands are already waiting; this one is skipped.
    Busy,
}

/// VTuber Plus, as the Host connects to it.
pub trait Link: Send + Sync + 'static {
    fn connected(&self) -> bool;
    fn send(&self, command: String) -> Result<(), LinkError>;
    /// Shows `face` and makes it the current one.
    fn express(&self, face: Face) -> Result<(), LinkError>;
}

#[derive(Debug, thiserror::Error)]
pub enum AvatarError {
    #[error("avatar.invalid")]
    Invalid,
    #[error("avatar.not_found")]
    NotFound,
    #[error("avatar.not_connected")]
    NotConnected,
    #[error("avatar.queue_full")]
    QueueFull,
    #[error(transparent)]
    Storage(#[from] RepositoryError),
}

/// The trimmed name when an interaction with these may be saved.
fn checked(name: &str, steps: &[Step], triggers: &[Trigger]) -> Result<String, AvatarError> {
    domain::valid(name, steps)
        .filter(|_| domain::valid_triggers(triggers, steps))
        .ok_or(AvatarError::Invalid)
}

/// Hears the key of the run that starts, or `None` once none is running.
type OnRunning = dyn Fn(Option<&str>) + Send + Sync;

struct Run {
    key: String,
    plan: Vec<Planned>,
}

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Run>,
    current: Option<(String, AbortHandle)>,
}

pub struct Avatar<R> {
    repo: R,
    link: Box<dyn Link>,
    queue: Mutex<Queue>,
    wake: Notify,
    on_running: Box<OnRunning>,
}

impl<R: InteractionRepository> Avatar<R> {
    /// Starts the runner; `on_running` hears the key of the run that starts (`None` once none is running). Needs a
    /// Tokio runtime.
    pub fn start(
        repo: R,
        link: impl Link,
        on_running: impl Fn(Option<&str>) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let avatar = Arc::new(Self {
            repo,
            link: Box::new(link),
            queue: Mutex::default(),
            wake: Notify::new(),
            on_running: Box::new(on_running),
        });
        tokio::spawn(Arc::clone(&avatar).work());
        avatar
    }

    pub async fn list(&self) -> Result<Vec<Interaction>, AvatarError> {
        Ok(self.repo.list().await?)
    }

    pub async fn create(
        &self,
        name: &str,
        steps: Vec<Step>,
        triggers: Vec<Trigger>,
    ) -> Result<Interaction, AvatarError> {
        let i = Interaction {
            id: uuid::Uuid::now_v7().to_string(),
            name: checked(name, &steps, &triggers)?,
            steps,
            triggers,
        };
        self.repo.insert(&i).await?;
        Ok(i)
    }

    pub async fn update(
        &self,
        id: &str,
        name: &str,
        steps: Vec<Step>,
        triggers: Vec<Trigger>,
    ) -> Result<Interaction, AvatarError> {
        let i = Interaction {
            id: id.into(),
            name: checked(name, &steps, &triggers)?,
            steps,
            triggers,
        };
        if !self.repo.update(&i).await? {
            return Err(AvatarError::NotFound);
        }
        Ok(i)
    }

    pub async fn delete(&self, id: &str) -> Result<(), AvatarError> {
        if !self.repo.delete(id).await? {
            return Err(AvatarError::NotFound);
        }
        Ok(())
    }

    /// Points every reward trigger on `from` at `to`; `false` when none was. Used when a reward is taken over.
    pub async fn repoint_reward(
        &self,
        from: &str,
        to: &str,
        title: &str,
    ) -> Result<bool, AvatarError> {
        let edit = |triggers: &mut Vec<Trigger>| {
            let mut used = false;
            for trigger in triggers {
                if let Trigger::Reward {
                    reward_id,
                    title: named,
                } = trigger
                    && reward_id == from
                {
                    *reward_id = to.into();
                    *named = title.into();
                    used = true;
                }
            }
            used
        };
        Ok(self.repo.edit_triggers(edit).await?)
    }

    /// Queues `steps` under `key` (an interaction's ID, or [`DRAFT`]); they run once the runs before them end.
    /// Refused while VTuber Plus is not connected, and when the queue is full.
    pub fn test(&self, key: &str, steps: &[Step]) -> Result<(), AvatarError> {
        if !domain::valid_steps(steps) {
            return Err(AvatarError::Invalid);
        }
        if !self.link.connected() {
            return Err(AvatarError::NotConnected);
        }
        self.enqueue(key, steps)
    }

    /// Queues every interaction `event` starts, in list order. While VTuber Plus is not connected they are skipped,
    /// never kept for later; ones past a full queue are dropped. Needs a Tokio runtime.
    pub fn fire(self: &Arc<Self>, event: Trigger) {
        let me = Arc::clone(self);
        tokio::spawn(async move {
            let all = match me.repo.list().await {
                Ok(all) => all,
                Err(e) => {
                    tracing::error!(code = "avatar.storage_failed", error = %e.0, "interactions not read");
                    return;
                }
            };
            let bound: Vec<_> = all
                .iter()
                .filter(|i| i.triggers.iter().any(|t| t.matches(&event)))
                .collect();
            if bound.is_empty() {
                return;
            }
            // Logged only when something was bound: most events start nothing.
            if !me.link.connected() {
                tracing::info!(?event, "VTuber Plus interactions skipped: not connected");
                return;
            }
            for i in bound {
                // A full queue logs it.
                let _ = me.enqueue(&i.id, &i.steps);
            }
        });
    }

    fn enqueue(&self, key: &str, steps: &[Step]) -> Result<(), AvatarError> {
        let mut queue = self.queue.lock().unwrap();
        if queue.waiting.len() >= QUEUE {
            tracing::warn!(key, "VTuber Plus interaction dropped: the queue is full");
            return Err(AvatarError::QueueFull);
        }
        queue.waiting.push_back(Run {
            key: key.into(),
            plan: domain::plan(steps, |n| fastrand::i32(0..n)),
        });
        drop(queue);
        self.wake.notify_one();
        Ok(())
    }

    /// Stops the run with `key` and drops the ones waiting with it.
    pub fn stop(&self, key: &str) {
        let mut queue = self.queue.lock().unwrap();
        queue.waiting.retain(|r| r.key != key);
        if let Some((current, task)) = &queue.current
            && current == key
        {
            task.abort();
        }
    }

    /// Stops the current run and drops every waiting one: VTuber Plus went away, and nothing is sent late.
    pub fn stop_all(&self) {
        let mut queue = self.queue.lock().unwrap();
        queue.waiting.clear();
        if let Some((_, task)) = &queue.current {
            task.abort();
        }
    }

    async fn work(self: Arc<Self>) {
        loop {
            // Taken, spawned and registered under one lock, so a stop can never miss it.
            let started = {
                let mut queue = self.queue.lock().unwrap();
                queue.waiting.pop_front().map(|run| {
                    let me = Arc::clone(&self);
                    let task = tokio::spawn(async move { me.execute(run.plan).await });
                    queue.current = Some((run.key.clone(), task.abort_handle()));
                    (run.key, task)
                })
            };
            let Some((key, task)) = started else {
                self.wake.notified().await;
                continue;
            };
            (self.on_running)(Some(&key));
            if let Ok(Err(LinkError::NotConnected)) = task.await {
                self.stop_all();
            }
            let idle = {
                let mut queue = self.queue.lock().unwrap();
                queue.current = None;
                queue.waiting.is_empty()
            };
            if idle {
                (self.on_running)(None);
            }
        }
    }

    async fn execute(&self, plan: Vec<Planned>) -> Result<(), LinkError> {
        for step in plan {
            let sent = match step {
                Planned::Wait(d) => {
                    tokio::time::sleep(d).await;
                    continue;
                }
                Planned::Send(command) => self.link.send(command),
                Planned::Express(face) => self.link.express(face),
            };
            match sent {
                Ok(()) => {}
                Err(LinkError::Busy) => {
                    tracing::warn!("VTuber Plus command skipped: too many waiting")
                }
                Err(e @ LinkError::NotConnected) => return Err(e),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
