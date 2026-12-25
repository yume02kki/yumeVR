use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, channel, sync_channel};
use std::thread;

const UPDATES_THAT_MAY_WAIT: usize = 2;

pub struct Process {
    child: Child,
    to_plugin: SyncSender<String>,
    from_plugin: Receiver<String>,
}

pub struct Heard {
    pub lines: Vec<String>,
    pub it_is_gone: bool,
}

impl Process {
    pub fn start(program: &Path) -> io::Result<Process> {
        let mut child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("the plugin has no pipes"));
        };
        let (to_plugin, waiting) = sync_channel::<String>(UPDATES_THAT_MAY_WAIT);
        thread::spawn(move || {
            for text in waiting {
                if input.write_all(text.as_bytes()).is_err() || input.flush().is_err() {
                    break;
                }
            }
        });
        let (heard, from_plugin) = channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else {
                    break;
                };
                if heard.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Process {
            child,
            to_plugin,
            from_plugin,
        })
    }

    pub fn tell(&self, text: String) {
        let _ = self.to_plugin.try_send(text);
    }

    pub fn heard(&self) -> Heard {
        let mut lines = Vec::new();
        loop {
            match self.from_plugin.try_recv() {
                Ok(line) => lines.push(line),
                Err(TryRecvError::Empty) => {
                    return Heard {
                        lines,
                        it_is_gone: false,
                    };
                }
                Err(TryRecvError::Disconnected) => {
                    return Heard {
                        lines,
                        it_is_gone: true,
                    };
                }
            }
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
