//! Native file dialogs run on a dedicated thread (Linux).

pub fn run<T>(dialog: impl FnOnce() -> Option<T> + Send + 'static) -> Option<T>
where
    T: Send + 'static,
{
    std::thread::spawn(dialog).join().ok().flatten()
}
