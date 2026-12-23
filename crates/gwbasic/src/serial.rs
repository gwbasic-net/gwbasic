//! Serial ports by their devices, such as /dev/cu.usbserial-1410. Without a name there is no port.

use gw_core::serial::{LineError, Parity, Port, Ports, Settings};
use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

/// The devices for COM1: and COM2:.
#[derive(Default)]
pub struct Devices(pub [Option<String>; 2]);

impl Ports for Devices {
    fn open(&mut self, number: u8, settings: &Settings) -> Result<Box<dyn Port>, LineError> {
        let name = self.0.get(usize::from(number) - 1).and_then(|n| n.as_ref());
        let line = Line::open(name.ok_or(LineError::Missing)?, *settings)?;
        Ok(Box::new(line))
    }
}

struct Line {
    file: File,
    settings: Settings,
    queue: VecDeque<u8>,
    received: u64,
}

fn speed(baud: u32) -> libc::speed_t {
    match baud {
        75 => libc::B75,
        110 => libc::B110,
        150 => libc::B150,
        600 => libc::B600,
        1200 => libc::B1200,
        1800 => libc::B1800,
        2400 => libc::B2400,
        4800 => libc::B4800,
        9600 => libc::B9600,
        19200 => libc::B19200,
        _ => libc::B300,
    }
}

/// Wait until something can be read or written. False if it takes too long.
fn ready(fd: RawFd, events: libc::c_short, time: Duration) -> bool {
    let mut p = libc::pollfd {
        fd,
        events,
        revents: 0,
    };
    // SAFETY: poll gets one valid pollfd.
    unsafe { libc::poll(&mut p, 1, time.as_millis() as libc::c_int) > 0 }
}

impl Line {
    fn open(name: &str, settings: Settings) -> Result<Self, LineError> {
        // Without O_NONBLOCK, opening a line with nobody at the other end can wait for ever.
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
            .open(name)
            .map_err(|_| LineError::Missing)?;
        let line = Line {
            file,
            settings,
            queue: VecDeque::new(),
            received: 0,
        };
        line.set_up()?;
        line.signals()?;
        Ok(line)
    }

    /// Mark and space parity have no setting everywhere, but with 7 bits they are an eighth
    /// one that is always the same.
    fn fixed_bit(&self) -> bool {
        matches!(self.settings.parity, Parity::Mark | Parity::Space) && self.settings.data == 7
    }

    fn set_up(&self) -> Result<(), LineError> {
        let fd = self.file.as_raw_fd();
        let s = &self.settings;
        // SAFETY: termios is plain data, filled by tcgetattr, and fd is open.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(fd, &mut t) != 0 {
                return Err(LineError::Missing);
            }
            libc::cfmakeraw(&mut t);
            t.c_cflag &= !(libc::CSIZE | libc::CSTOPB | libc::PARENB | libc::PARODD);
            t.c_cflag |= libc::CREAD | libc::CLOCAL | libc::HUPCL;
            t.c_cflag |= match s.data {
                5 => libc::CS5,
                6 => libc::CS6,
                7 if !self.fixed_bit() => libc::CS7,
                _ => libc::CS8,
            };
            match s.parity {
                Parity::Even => t.c_cflag |= libc::PARENB,
                Parity::Odd => t.c_cflag |= libc::PARENB | libc::PARODD,
                _ => {}
            }
            if s.half_stops > 2 {
                t.c_cflag |= libc::CSTOPB;
            }
            libc::cfsetspeed(&mut t, speed(s.baud));
            if libc::tcsetattr(fd, libc::TCSANOW, &t) != 0 {
                return Err(LineError::Broken);
            }
            // What is not a real line, such as a pseudo terminal, has no signals.
            let (on, off) = (libc::TIOCM_DTR, libc::TIOCM_RTS);
            libc::ioctl(fd, libc::TIOCMBIS as _, &on);
            let how = if s.rts {
                libc::TIOCMBIS
            } else {
                libc::TIOCMBIC
            };
            libc::ioctl(fd, how as _, &off);
        }
        Ok(())
    }

    /// Wait for CTS, DSR and CD, each as long as the options say.
    fn signals(&self) -> Result<(), LineError> {
        let start = Instant::now();
        let s = &self.settings;
        loop {
            let mut on: libc::c_int = 0;
            // SAFETY: TIOCMGET writes one int.
            if unsafe { libc::ioctl(self.file.as_raw_fd(), libc::TIOCMGET as _, &mut on) } != 0 {
                return Ok(());
            }
            let missing = [
                (s.cts, libc::TIOCM_CTS),
                (s.dsr, libc::TIOCM_DSR),
                (s.cd, libc::TIOCM_CAR),
            ]
            .into_iter()
            .filter(|(time, signal)| *time > 0 && on & signal == 0)
            .map(|(time, _)| time)
            .min();
            match missing {
                None => return Ok(()),
                Some(ms) if start.elapsed() >= Duration::from_millis(ms.into()) => {
                    return Err(LineError::Timeout)
                }
                Some(_) => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    fn fetch(&mut self) {
        let mut buffer = [0; 1024];
        // An error or the end is a line where nothing more comes.
        while let Ok(n @ 1..) = self.file.read(&mut buffer) {
            let mask = if self.fixed_bit() { 0x7F } else { 0xFF };
            self.queue.extend(buffer[..n].iter().map(|c| c & mask));
            self.received += n as u64;
        }
    }
}

impl Port for Line {
    fn waiting(&mut self) -> usize {
        self.fetch();
        self.queue.len()
    }
    fn read(&mut self) -> Option<u8> {
        if self.queue.is_empty() {
            self.fetch();
        }
        self.queue.pop_front()
    }
    fn received(&mut self) -> u64 {
        self.fetch();
        self.received
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), LineError> {
        self.signals()?;
        let mut bytes = bytes.to_vec();
        if self.fixed_bit() {
            let mark = self.settings.parity == Parity::Mark;
            for b in &mut bytes {
                *b = *b & 0x7F | u8::from(mark) << 7;
            }
        }
        let mut rest = &bytes[..];
        while !rest.is_empty() {
            match self.file.write(rest) {
                Ok(n) => rest = &rest[n..],
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if !ready(
                        self.file.as_raw_fd(),
                        libc::POLLOUT,
                        Duration::from_secs(10),
                    ) {
                        return Err(LineError::Timeout);
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return Err(LineError::Broken),
            }
        }
        Ok(())
    }
    fn wait(&mut self) {
        let time = Duration::from_millis(20);
        let start = Instant::now();
        // A line that was cut is always ready.
        if ready(self.file.as_raw_fd(), libc::POLLIN, time) && self.waiting() == 0 {
            std::thread::sleep(time.saturating_sub(start.elapsed()));
        }
    }
}

impl Drop for Line {
    /// What was written still goes out, unless the other end does not take it.
    fn drop(&mut self) {
        let fd = self.file.as_raw_fd();
        let mut last = libc::c_int::MAX;
        let mut since = Instant::now();
        loop {
            let mut left: libc::c_int = 0;
            // SAFETY: TIOCOUTQ writes one int.
            if unsafe { libc::ioctl(fd, libc::TIOCOUTQ as _, &mut left) } != 0 || left <= 0 {
                break;
            }
            if left < last {
                (last, since) = (left, Instant::now());
            } else if since.elapsed() > Duration::from_secs(1) {
                // SAFETY: drops what is queued, so that closing does not wait for it.
                unsafe { libc::tcflush(fd, libc::TCOFLUSH) };
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
