//! What every running server of a program shares: `Http.serve`,
//! `Net.serve_tcp` and `Net.serve_udp` all stop on the same Ctrl-C or
//! SIGTERM.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

/// Whether Ctrl-C or SIGTERM came while a server ran; servers then stop
/// taking work, and later ones return at once.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// How many `Http.serve`, `Net.serve_tcp` and `Net.serve_udp` calls are
/// running.
static SERVING: AtomicUsize = AtomicUsize::new(0);

static WATCHING: std::sync::Once = std::sync::Once::new();

/// A server starts: from then on Ctrl-C and SIGTERM stop servers.
pub(crate) fn begin() {
    watch_for_stop();
    SERVING.fetch_add(1, Ordering::SeqCst);
}

/// A server returned.
pub(crate) fn end() {
    SERVING.fetch_sub(1, Ordering::SeqCst);
}

/// Whether the servers were told to stop.
pub(crate) fn stopped() -> bool {
    STOPPED.load(Ordering::SeqCst)
}

/// Completes once the servers were told to stop.
pub(crate) async fn until_stopped() {
    while !stopped() {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Starts listening for Ctrl-C and SIGTERM, once, and returns when the
/// handlers are in place. The first signal while a server runs stops the
/// servers; one when none runs, or a second one, ends the program as the
/// signal would have without the handlers.
fn watch_for_stop() {
    WATCHING.call_once(|| {
        let (ready, listening) = std::sync::mpsc::channel::<()>();
        let watcher = std::thread::Builder::new()
            .name("rsc-server-stop".into())
            .spawn(move || {
                let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                runtime.block_on(async move {
                    #[cfg(unix)]
                    {
                        use tokio::signal::unix::{SignalKind, signal};
                        let (Ok(mut interrupt), Ok(mut terminate)) = (
                            signal(SignalKind::interrupt()),
                            signal(SignalKind::terminate()),
                        ) else {
                            return;
                        };
                        let _ = ready.send(());
                        loop {
                            let code = tokio::select! {
                                _ = interrupt.recv() => 130,
                                _ = terminate.recv() => 143,
                            };
                            stop_or_exit(code);
                        }
                    }
                    #[cfg(not(unix))]
                    {
                        let _ = ready.send(());
                        loop {
                            if tokio::signal::ctrl_c().await.is_err() {
                                return;
                            }
                            stop_or_exit(130);
                        }
                    }
                });
            });
        if watcher.is_ok() {
            let _ = listening.recv_timeout(Duration::from_secs(5));
        }
    });
}

/// Stops the running servers on the first signal; ends the program with
/// `code` when none runs or they were told already.
fn stop_or_exit(code: i32) {
    if SERVING.load(Ordering::SeqCst) == 0 || STOPPED.swap(true, Ordering::SeqCst) {
        std::process::exit(code);
    }
}
