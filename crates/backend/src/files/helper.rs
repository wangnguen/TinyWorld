//! The overlay's side of the worker: starts it, passes on what it tells and ends it.

use super::{FLAG, Order, Reason, Start, Told, Writing};
use serde::Serialize;
use std::io::{self, BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};
use windows::Win32::UI::Shell::{ILCreateFromPathW, SHOpenFolderAndSelectItems};
use windows::core::HSTRING;

/// A worker that should stop but does not is ended after this.
const GOODBYE: Duration = Duration::from_secs(3);

/// A worker for one drop. It stops when this goes.
pub struct Helper {
    orders: Sender<Order>,
}

impl Helper {
    /// Starts a worker without waiting for it. `on` hears what it tells, on another thread, and `Told::Failed` in any case
    /// when it ends without a result.
    pub fn start(start: Start, on: impl Fn(Told) + Send + Sync + 'static) -> Self {
        let (orders, taken) = mpsc::channel();
        std::thread::spawn(move || {
            let on = Arc::new(on);
            if let Err(e) = attend(&start, &taken, &on) {
                log!("Files, worker: {e}");
                on(Told::Failed(Reason::Unknown));
            }
        });
        Self { orders }
    }

    pub fn order(&self, order: Order) {
        let _ = self.orders.send(order);
    }
}

fn attend(start: &Start, orders: &Receiver<Order>, on: &Arc<impl Fn(Told) + Send + Sync + 'static>) -> io::Result<()> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg(FLAG)
        // Not the folder of the files: it could not be renamed meanwhile.
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0)
        .spawn()?;
    let writing = Writing::default();
    if let Some(output) = child.stdout.take() {
        let (on, writing) = (on.clone(), writing.clone());
        std::thread::spawn(move || {
            let mut over = false;
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                match serde_json::from_str(&line) {
                    Ok(Told::Writing(path)) => writing.add(path),
                    Ok(Told::Note(text)) => log!("Files: {text}"),
                    Ok(told) => {
                        over |= matches!(told, Told::Saved(_) | Told::Failed(_));
                        on(told);
                    }
                    Err(e) => log!("Files, worker said: {e}"),
                }
            }
            if !over {
                on(Told::Failed(Reason::Unknown));
            }
        });
    }
    let mut input = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
    say(&mut input, start)?;
    let mut can_stop = true;
    // Until the `Helper` goes. A worker that is gone already is told by the thread above.
    for order in orders {
        can_stop = order.job.can_stop();
        let _ = say(&mut input, &order);
    }
    drop(input);
    end(&mut child, can_stop);
    writing.remove();
    Ok(())
}

fn say(input: &mut ChildStdin, line: &impl Serialize) -> io::Result<()> {
    writeln!(input, "{}", serde_json::to_string(line)?)?;
    input.flush()
}

fn end(child: &mut Child, can_stop: bool) {
    if can_stop {
        let until = Instant::now() + GOODBYE;
        while Instant::now() < until {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let _ = child.kill();
    }
    let _ = child.wait();
}

/// Opens the folder of `path` in Explorer with `path` selected.
pub fn reveal(path: &Path) {
    let path = HSTRING::from(path);
    // Explorer may take its time to answer.
    std::thread::spawn(move || {
        // SAFETY: COM is ready on this thread until the last line, and the list of the path is freed once.
        unsafe {
            if CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_err() {
                return;
            }
            let item = ILCreateFromPathW(&path);
            if item.is_null() {
                log!("Files: nothing to show at {path}");
            } else {
                if let Err(e) = SHOpenFolderAndSelectItems(item, None, 0) {
                    log!("Files: Explorer did not open: {e}");
                }
                CoTaskMemFree(Some(item.cast()));
            }
            CoUninitialize();
        }
    });
}
