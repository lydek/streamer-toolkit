//! VTuber Plus: the WebSocket server it runs on this machine (`ws://<address>/vtplus`). It never replies, not even
//! to an unknown command, so "connected" means the socket is open and nothing more. VTuber Plus not running is a
//! normal state: the connection retries on its own and only changes are logged.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use crate::Backoff;

/// The longest wait between attempts: VTuber Plus is on this machine, so it shows as connected soon after it opens.
const MAX_WAIT: Duration = Duration::from_secs(5);
/// Covers TCP and the upgrade.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// `ws://<host>:<port>/vtplus` for `address` when it is on this machine exactly (see
/// [`crate::singing_booth::normalized_address`]), so a setting can never connect elsewhere.
pub fn url(address: &str) -> Option<String> {
    Some(format!(
        "ws://{}/vtplus",
        crate::singing_booth::normalized_address(address)?
    ))
}

/// The expressions VTuber Plus takes (VRM 0.x presets; names are case-sensitive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Expression {
    Joy,
    Angry,
    Sorrow,
    Fun,
    Surprised,
    /// Back to the avatar's own face.
    #[default]
    Neutral,
}

impl Expression {
    /// The command that shows it. VTuber Plus ignores a duration, so a face stays until another one is sent.
    pub fn command(self) -> &'static str {
        match self {
            Self::Joy => "VTP_Expression:Joy",
            Self::Angry => "VTP_Expression:Angry",
            Self::Sorrow => "VTP_Expression:Sorrow",
            Self::Fun => "VTP_Expression:Fun",
            Self::Surprised => "VTP_Expression:Surprised",
            Self::Neutral => "VTP_Expression:Neutral",
        }
    }
}

/// Keeps a connection to `url` open, reconnecting with backoff (at most [`MAX_WAIT`] between attempts), sends each
/// command from `commands` while connected (ones that arrive while it is not are dropped), and calls `report` with
/// whether one is open each time that changes. Runs until aborted.
pub async fn run(url: String, mut commands: mpsc::Receiver<String>, report: impl Fn(bool)) {
    let mut backoff = Backoff::default();
    loop {
        // Commands sent while disconnected were already refused; never play them late.
        while commands.try_recv().is_ok() {}
        match tokio::time::timeout(CONNECT_TIMEOUT, tokio_tungstenite::connect_async(&url)).await {
            Ok(Ok((socket, _))) => {
                backoff.up();
                report(true);
                tracing::info!("VTuber Plus connected");
                let (mut tx, mut rx) = socket.split();
                loop {
                    tokio::select! {
                        // VTuber Plus sends nothing: the stream ends when it closes.
                        incoming = rx.next() => if !matches!(incoming, Some(Ok(_))) { break },
                        Some(command) = commands.recv() => {
                            if tx.send(Message::text(command)).await.is_err() {
                                break;
                            }
                        }
                    }
                }
                report(false);
                tracing::info!("VTuber Plus disconnected");
            }
            Ok(Err(e)) => tracing::debug!("VTuber Plus not reachable: {e}"),
            Err(_) => tracing::debug!("VTuber Plus did not answer in time"),
        }
        tokio::time::sleep(wait(&mut backoff)).await;
    }
}

fn wait(backoff: &mut Backoff) -> Duration {
    backoff.ended().min(MAX_WAIT)
}

#[cfg(test)]
mod tests {
    use tokio::{net::TcpListener, sync::mpsc};

    use super::*;

    #[test]
    fn url_only_on_this_machine() {
        assert_eq!(
            url("localhost:4430").as_deref(),
            Some("ws://localhost:4430/vtplus")
        );
        assert_eq!(
            url(" 127.0.0.1:4430 ").as_deref(),
            Some("ws://127.0.0.1:4430/vtplus")
        );
        for bad in [
            "example.com:4430",
            "192.168.0.2:4430",
            "localhost",
            "localhost:0",
            "localhost:+1",
        ] {
            assert_eq!(url(bad), None, "{bad}");
        }
    }

    #[test]
    fn expressions_use_the_case_vtuber_plus_expects() {
        assert_eq!(Expression::Joy.command(), "VTP_Expression:Joy");
        assert_eq!(Expression::Surprised.command(), "VTP_Expression:Surprised");
        assert_eq!(Expression::default().command(), "VTP_Expression:Neutral");
    }

    #[tokio::test]
    async fn sends_commands_and_reconnects_after_vtuber_plus_closes() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (seen, mut reports) = mpsc::unbounded_channel();
        let (commands, waiting) = mpsc::channel(8);
        let task = tokio::spawn(run(
            format!("ws://127.0.0.1:{port}/vtplus"),
            waiting,
            move |c| {
                seen.send(c).unwrap();
            },
        ));
        let next = async |reports: &mut mpsc::UnboundedReceiver<bool>| {
            tokio::time::timeout(Duration::from_secs(10), reports.recv())
                .await
                .expect("a report in time")
                .unwrap()
        };

        let (tcp, _) = listener.accept().await.unwrap();
        let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
        assert!(next(&mut reports).await);
        commands.send("VTP_Confetti".into()).await.unwrap();
        let got = tokio::time::timeout(Duration::from_secs(10), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(got.into_text().unwrap().as_str(), "VTP_Confetti");
        // VTuber Plus closes: not connected, then connected again once it is back.
        drop(socket);
        assert!(!next(&mut reports).await);
        let (tcp, _) = listener.accept().await.unwrap();
        let _socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
        assert!(next(&mut reports).await);
        task.abort();
    }

    #[test]
    fn waits_at_most_five_seconds_between_attempts() {
        let mut backoff = Backoff::default();
        let secs: Vec<u64> = (0..6).map(|_| wait(&mut backoff).as_secs()).collect();
        assert_eq!(secs, [1, 2, 4, 5, 5, 5]);
    }
}
