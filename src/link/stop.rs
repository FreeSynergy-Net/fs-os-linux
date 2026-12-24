//! The request to stop this program on Unix: SIGTERM and SIGINT.
//!
//! Pattern: Strategy ([`StopSignal`] of the Unix way).

use std::io;

use fs_kernel_os::link::StopSignal;
use futures::future::LocalBoxFuture;

/// SIGTERM (a stop request of the system) and SIGINT (Ctrl-C).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct UnixStop;

impl StopSignal for UnixStop {
    fn register(&self) -> io::Result<LocalBoxFuture<'static, ()>> {
        // `signal` registers at once; `tokio::signal::ctrl_c()` would only register when first polled, and a stop that comes
        // while the program opens its store must reach the clean shutdown, not kill the process.
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        let mut int = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
        Ok(Box::pin(async move {
            tokio::select! {
                _ = int.recv() => {}
                _ = term.recv() => {}
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use fs_kernel_os::link::StopSignal;

    use super::UnixStop;

    /// The stop request is registered NOW: a SIGTERM sent before the future is polled is remembered and resolves it. Hand mutant:
    /// only SIGINT is listened to (the future never resolves).
    #[test]
    fn a_sigterm_after_registering_resolves_the_future_even_before_it_is_polled() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let stop = UnixStop.register().unwrap();
            rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::TERM)
                .unwrap();
            tokio::time::timeout(Duration::from_secs(5), stop)
                .await
                .expect("the stop request resolved");
        });
    }
}
