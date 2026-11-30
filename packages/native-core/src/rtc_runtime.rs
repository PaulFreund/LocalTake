//! Per-link task ownership around the selected Tokio adapter. The library's
//! close() may abort its driver without joining it. Observe actual future Drop
//! before declaring the link retired; no global runtime or reactor pool.
use std::{
    future::Future,
    io,
    net::SocketAddr,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Duration,
};
use tokio::sync::watch;
use webrtc::runtime::{
    AsyncInterval, AsyncTcpListener, AsyncTcpStream, AsyncUdpSocket, JoinHandle, Runtime,
    TokioRuntime,
};

type Task = Pin<Box<dyn Future<Output = ()> + Send>>;
#[derive(Debug)]
pub(crate) struct OwnedRuntime {
    base: TokioRuntime,
    tasks: watch::Sender<usize>,
}
impl OwnedRuntime {
    pub(crate) fn new() -> Self {
        Self {
            base: TokioRuntime,
            tasks: watch::channel(0).0,
        }
    }
    pub(crate) async fn idle(&self) {
        let mut observed = self.tasks.subscribe();
        let _ = observed.wait_for(|count| *count == 0).await;
    }
}
struct OwnedTask {
    future: Option<Task>,
    tasks: watch::Sender<usize>,
}
impl OwnedTask {
    fn finish(&mut self) {
        if let Some(future) = self.future.take() {
            // Drop the driver and its sockets BEFORE publishing zero, including
            // cancellation before its first poll and panic unwinding.
            drop(future);
            self.tasks.send_modify(|count| *count -= 1);
        }
    }
}
impl Future for OwnedTask {
    type Output = ();
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let this = self.get_mut();
        if this.future.as_mut().unwrap().as_mut().poll(cx).is_ready() {
            this.finish();
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}
impl Drop for OwnedTask {
    fn drop(&mut self) {
        self.finish();
    }
}
impl Runtime for OwnedRuntime {
    fn spawn(&self, future: Task) -> Box<dyn JoinHandle> {
        self.tasks.send_modify(|count| *count += 1);
        self.base.spawn(Box::pin(OwnedTask {
            future: Some(future),
            tasks: self.tasks.clone(),
        }))
    }
    // Runtime::spawn_reactor's default delegates to our tracked spawn. The
    // LocalTake builder keeps the dedicated reactor pool disabled.
    fn wrap_udp_socket(&self, socket: std::net::UdpSocket) -> io::Result<Arc<dyn AsyncUdpSocket>> {
        self.base.wrap_udp_socket(socket)
    }
    fn wrap_tcp_listener(
        &self,
        listener: std::net::TcpListener,
    ) -> io::Result<Arc<dyn AsyncTcpListener>> {
        self.base.wrap_tcp_listener(listener)
    }
    fn connect_tcp<'a>(
        &'a self,
        remote: SocketAddr,
    ) -> Pin<Box<dyn Future<Output = io::Result<Arc<dyn AsyncTcpStream>>> + Send + 'a>> {
        self.base.connect_tcp(remote)
    }
    fn resolve_host<'a>(
        &'a self,
        host: &'a str,
    ) -> Pin<Box<dyn Future<Output = io::Result<Vec<SocketAddr>>> + Send + 'a>> {
        self.base.resolve_host(host)
    }
    fn sleep(&self, duration: Duration) -> Pin<Box<dyn Future<Output = ()> + Send + 'static>> {
        self.base.sleep(duration)
    }
    fn interval(&self, duration: Duration) -> Box<dyn AsyncInterval> {
        self.base.interval(duration)
    }
    fn block_on(&self, future: Pin<Box<dyn Future<Output = ()> + '_>>) {
        self.base.block_on(future)
    }
    fn yield_now(&self) -> Pin<Box<dyn Future<Output = ()> + Send + 'static>> {
        self.base.yield_now()
    }
    fn name(&self) -> &'static str {
        "localtake-tokio"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    struct Resource(Arc<AtomicBool>);
    impl Drop for Resource {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    #[tokio::test]
    async fn aborted_unpolled_task_drops_its_resources_before_idle() {
        let runtime = OwnedRuntime::new();
        let dropped = Arc::new(AtomicBool::new(false));
        let resource = Resource(dropped.clone());
        let task = runtime.spawn(Box::pin(async move {
            let _resource = resource;
            std::future::pending::<()>().await;
        }));
        assert_eq!(*runtime.tasks.borrow(), 1);
        task.abort();
        tokio::time::timeout(Duration::from_secs(1), runtime.idle())
            .await
            .unwrap();
        assert!(dropped.load(Ordering::SeqCst));
        assert!(task.is_finished());
        assert_eq!(*runtime.tasks.borrow(), 0);
    }
}
