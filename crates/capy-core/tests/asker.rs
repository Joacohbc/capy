//! The process that asked in a terminal: parsing `/proc/<pid>/stat` and checking who is in front.

use capy_core::control::asker::{in_front_of, is_in_front, parse_stat, Process, Stat};
use std::os::fd::RawFd;
use std::time::{Duration, Instant};

const STAT: &str = "12 (a b) c) S 1 12 12 34817 40 4194560 0 0 0 0 0 0 0 0 20 0 1 0 9876 100 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0";

#[test]
fn a_stat_line_gives_its_parent_terminal_foreground_and_start() {
    assert_eq!(parse_stat(STAT), Some(Stat { is_dead: false, parent: 1, front: 40, started: 9876 }));
    let too_few = "12 (a b) c) S 1 12 12 34817 40 4194560 0 0 0 0 0 0 0 0 20 0 1 0";
    assert_eq!(parse_stat(too_few), None);
    assert_eq!(parse_stat(""), None);
    assert_eq!(parse_stat(&STAT.replace(" S 1 ", " S x ")), None, "letters instead of a number");
    assert_eq!(parse_stat(&STAT.replace(" 9876 ", " 9x76 ")), None, "letters instead of the start time");
}

struct Pty {
    master: RawFd,
    shell: libc::pid_t,
    child: libc::pid_t,
    to_shell: RawFd,
    from_shell: RawFd,
}

impl Pty {
    fn spawn() -> Self {
        let mut pid_pipe = [0; 2];
        let mut control = [0; 2];
        let mut ack = [0; 2];
        unsafe {
            assert_eq!(libc::pipe(pid_pipe.as_mut_ptr()), 0);
            assert_eq!(libc::pipe(control.as_mut_ptr()), 0);
            assert_eq!(libc::pipe(ack.as_mut_ptr()), 0);
        }
        let mut master = -1;
        // SAFETY: valid pointers for the pty; the child only makes async-signal-safe syscalls.
        let shell = unsafe { libc::forkpty(&mut master, std::ptr::null_mut(), std::ptr::null(), std::ptr::null()) };
        assert!(shell >= 0, "forkpty failed: {}", std::io::Error::last_os_error());
        if shell == 0 {
            unsafe {
                libc::close(pid_pipe[0]);
                libc::close(control[1]);
                libc::close(ack[0]);
                libc::signal(libc::SIGTTOU, libc::SIG_IGN);
                libc::signal(libc::SIGTTIN, libc::SIG_IGN);
                let child = libc::fork();
                if child < 0 {
                    libc::_exit(3);
                }
                if child == 0 {
                    libc::close(pid_pipe[1]);
                    libc::close(control[0]);
                    libc::close(ack[1]);
                    libc::setpgid(0, 0);
                    loop {
                        libc::pause();
                    }
                }
                libc::setpgid(child, child);
                let size = std::mem::size_of::<libc::pid_t>();
                if libc::write(pid_pipe[1], (&child as *const libc::pid_t).cast(), size) != size as isize {
                    libc::_exit(4);
                }
                libc::close(pid_pipe[1]);
                let mut byte = 0u8;
                if libc::read(control[0], (&mut byte as *mut u8).cast(), 1) != 1 {
                    libc::_exit(5);
                }
                libc::close(control[0]);
                if libc::tcsetpgrp(0, child) != 0 {
                    libc::_exit(6);
                }
                let ok = [1u8];
                libc::write(ack[1], ok.as_ptr().cast(), 1);
                loop {
                    libc::pause();
                }
            }
        }
        unsafe {
            libc::close(pid_pipe[1]);
            libc::close(control[0]);
            libc::close(ack[1]);
        }
        let child = read_pid(pid_pipe[0]);
        unsafe { libc::close(pid_pipe[0]) };
        Self { master, shell, child, to_shell: control[1], from_shell: ack[0] }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        unsafe {
            libc::kill(self.child, libc::SIGKILL);
            libc::kill(self.shell, libc::SIGKILL);
            libc::waitpid(self.shell, std::ptr::null_mut(), 0);
            libc::close(self.master);
            libc::close(self.to_shell);
            libc::close(self.from_shell);
        }
    }
}

fn read_pid(fd: RawFd) -> libc::pid_t {
    let mut bytes = [0u8; std::mem::size_of::<libc::pid_t>()];
    let mut got = 0;
    while got < bytes.len() {
        // SAFETY: writing at most the remaining bytes of the local buffer.
        let n = unsafe { libc::read(fd, bytes[got..].as_mut_ptr().cast(), bytes.len() - got) };
        assert!(n > 0, "the shell did not send its child pid: {n}");
        got += n as usize;
    }
    libc::pid_t::from_ne_bytes(bytes)
}

fn write_byte(fd: RawFd) {
    let byte = [1u8];
    // SAFETY: one byte from a live local slice.
    let n = unsafe { libc::write(fd, byte.as_ptr().cast(), 1) };
    assert_eq!(n, 1);
}

fn read_byte(fd: RawFd) -> u8 {
    let mut byte = [0u8];
    // SAFETY: one byte into a live local buffer.
    let n = unsafe { libc::read(fd, byte.as_mut_ptr().cast(), 1) };
    assert_eq!(n, 1);
    byte[0]
}

fn wait_for(mut cond: impl FnMut() -> bool) {
    let start = Instant::now();
    while !cond() {
        assert!(start.elapsed() < Duration::from_secs(5), "timed out waiting for the foreground process");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_process_in_front_is_found_from_its_child_and_checked_by_start_time() {
    let pty = Pty::spawn();
    let child = pty.child as u32;
    wait_for(|| in_front_of(child, std::process::id()).is_some_and(|process| process.pid == pty.shell as u32));
    let shell = in_front_of(child, std::process::id()).expect("the terminal has a foreground process");
    assert_eq!(shell.pid, pty.shell as u32);
    assert!(shell.started > 0);
    assert!(is_in_front(&shell));
    assert!(!is_in_front(&Process { pid: shell.pid, started: shell.started + 1 }), "another start time is another process");

    write_byte(pty.to_shell);
    assert_eq!(read_byte(pty.from_shell), 1);
    wait_for(|| in_front_of(child, std::process::id()).is_some_and(|process| process.pid == pty.child as u32));
    let front = in_front_of(child, std::process::id()).unwrap();
    assert_eq!(front.pid, pty.child as u32);
    assert!(is_in_front(&front));
    assert!(!is_in_front(&shell), "the shell is no longer in front");

    let dead = unsafe { libc::fork() };
    assert!(dead >= 0);
    if dead == 0 {
        unsafe { libc::_exit(0) };
    }
    wait_for(|| std::fs::read_to_string(format!("/proc/{dead}/stat")).is_ok_and(|line| parse_stat(&line).is_some_and(|stat| stat.is_dead)));
    assert!(!is_in_front(&Process::of(dead as u32).unwrap()), "one that ended and is still listed is not in front");
    let mut status = 0;
    unsafe { libc::waitpid(dead, &mut status, 0) };
    assert!(!is_in_front(&Process { pid: dead as u32, started: 1 }), "a dead process is not in front");
}
