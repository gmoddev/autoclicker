use crate::{native::*, KeyboardHook, MouseHook};
use std::{sync::mpsc, thread};

pub struct HookWorker {
    ThreadId: u32,
    Worker: Option<thread::JoinHandle<()>>,
}
impl HookWorker {
    pub fn Start() -> Result<Self, String> {
        let (Ready, Receive) = mpsc::sync_channel(1);
        let Worker = thread::Builder::new()
            .name("PulseClickInput".into())
            .spawn(move || unsafe {
                let mut Message = MSG::default();
                // Establish the thread queue before advertising readiness/shutdown support.
                PeekMessageW(&mut Message, 0, 0, 0, 0);
                let Instance = GetModuleHandleW(std::ptr::null());
                let Keyboard = SetWindowsHookExW(13, Some(KeyboardHook), Instance, 0);
                let Mouse = SetWindowsHookExW(14, Some(MouseHook), Instance, 0);
                if Keyboard == 0 || Mouse == 0 {
                    let Error = GetLastError();
                    if Keyboard != 0 {
                        UnhookWindowsHookEx(Keyboard);
                    }
                    if Mouse != 0 {
                        UnhookWindowsHookEx(Mouse);
                    }
                    let _ = Ready.send(Err(format!(
                        "Global input hooks unavailable (Windows error {Error})."
                    )));
                    return;
                }
                if Ready.send(Ok(GetCurrentThreadId())).is_ok() {
                    // This thread handles hooks only: no UI work, file IO or input injection.
                    while GetMessageW(&mut Message, 0, 0, 0) > 0 {
                        TranslateMessage(&Message);
                        DispatchMessageW(&Message);
                    }
                }
                UnhookWindowsHookEx(Keyboard);
                UnhookWindowsHookEx(Mouse);
            })
            .map_err(|E| format!("Could not start the input thread: {E}"))?;
        match Receive.recv() {
            Ok(Ok(ThreadId)) => Ok(Self {
                ThreadId,
                Worker: Some(Worker),
            }),
            Other => {
                let _ = Worker.join();
                Err(match Other {
                    Ok(Err(E)) => E,
                    _ => "The input thread stopped during startup.".into(),
                })
            }
        }
    }
}
impl Drop for HookWorker {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.ThreadId, 0x12, 0, 0);
        }
        if let Some(Worker) = self.Worker.take() {
            let _ = Worker.join();
        }
    }
}
