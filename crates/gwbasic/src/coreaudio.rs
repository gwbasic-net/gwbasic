//! Audio output on macOS through an Audio Queue. The framework is loaded while running, so
//! the program also links where Apple's SDK is missing.

use crate::sound::{lock, Shared, Voice, RATE};
use libc::{c_char, c_void};
use std::ffi::CStr;
use std::sync::Mutex;

pub const TOOLBOX: &CStr = c"/System/Library/Frameworks/AudioToolbox.framework/AudioToolbox";

/// Three buffers of about 11 ms.
const BUFFERS: usize = 3;
const FRAMES: usize = 512;

/// AudioStreamBasicDescription
#[repr(C)]
struct Format {
    sample_rate: f64,
    format_id: u32,
    format_flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels_per_frame: u32,
    bits_per_channel: u32,
    reserved: u32,
}

/// AudioQueueBuffer, as far as it is used here.
#[repr(C)]
struct Buffer {
    capacity: u32,
    data: *mut c_void,
    size: u32,
}

type Queue = *mut c_void;
type Status = i32;
type Callback = extern "C" fn(*mut c_void, Queue, *mut Buffer);
type NewOutput = unsafe extern "C" fn(
    *const Format,
    Callback,
    *mut c_void,
    *mut c_void,
    *const c_void,
    u32,
    *mut Queue,
) -> Status;
type Allocate = unsafe extern "C" fn(Queue, u32, *mut *mut Buffer) -> Status;
type Enqueue = unsafe extern "C" fn(Queue, *mut Buffer, u32, *const c_void) -> Status;
type Start = unsafe extern "C" fn(Queue, *const c_void) -> Status;

/// What the callback needs. Lives as long as the program.
struct Player {
    voice: Shared,
    enqueue: Enqueue,
}

/// kAudioFormatLinearPCM
const LPCM: u32 = u32::from_be_bytes(*b"lpcm");
/// Signed integers, packed.
const FLAGS: u32 = 4 | 8;

fn render(voice: &Mutex<Voice>, buffer: &mut Buffer) {
    let size = FRAMES * 2;
    // SAFETY: the buffer was allocated with this size, and nothing else uses it while the
    // queue has handed it to us.
    let out = unsafe { std::slice::from_raw_parts_mut(buffer.data.cast::<i16>(), FRAMES) };
    lock(voice).render(out);
    buffer.size = size as u32;
}

extern "C" fn fill(player: *mut c_void, queue: Queue, buffer: *mut Buffer) {
    // SAFETY: `player` is the leaked Player given to AudioQueueNewOutput, and the queue
    // passes one of its own buffers.
    unsafe {
        let player = &*player.cast::<Player>();
        render(&player.voice, &mut *buffer);
        (player.enqueue)(queue, buffer, 0, std::ptr::null());
    }
}

/// Play what `voice` renders until the program ends. False if that does not work.
pub fn open(library: &CStr, voice: &Shared) -> bool {
    // SAFETY: the types above are those of AudioQueue.h, and every pointer handed over is
    // valid for the call or, for Player, for good.
    unsafe {
        let lib = libc::dlopen(library.as_ptr(), libc::RTLD_NOW);
        if lib.is_null() {
            return false;
        }
        let find = |name: &CStr| -> *mut c_void {
            let name: *const c_char = name.as_ptr();
            libc::dlsym(lib, name)
        };
        let new_output = find(c"AudioQueueNewOutput");
        let allocate = find(c"AudioQueueAllocateBuffer");
        let enqueue = find(c"AudioQueueEnqueueBuffer");
        let start = find(c"AudioQueueStart");
        if [new_output, allocate, enqueue, start].contains(&std::ptr::null_mut()) {
            return false;
        }
        let new_output: NewOutput = std::mem::transmute(new_output);
        let allocate: Allocate = std::mem::transmute(allocate);
        let enqueue: Enqueue = std::mem::transmute(enqueue);
        let start: Start = std::mem::transmute(start);

        let format = Format {
            sample_rate: RATE.into(),
            format_id: LPCM,
            format_flags: FLAGS,
            bytes_per_packet: 2,
            frames_per_packet: 1,
            bytes_per_frame: 2,
            channels_per_frame: 1,
            bits_per_channel: 16,
            reserved: 0,
        };
        let player: *mut Player = Box::leak(Box::new(Player {
            voice: voice.clone(),
            enqueue,
        }));
        let mut queue: Queue = std::ptr::null_mut();
        let none = std::ptr::null_mut();
        if new_output(&format, fill, player.cast(), none, none, 0, &mut queue) != 0 {
            return false;
        }
        for _ in 0..BUFFERS {
            let mut buffer = std::ptr::null_mut();
            if allocate(queue, (FRAMES * 2) as u32, &mut buffer) != 0 {
                return false;
            }
            fill(player.cast(), queue, buffer);
        }
        start(queue, std::ptr::null()) == 0
    }
}
