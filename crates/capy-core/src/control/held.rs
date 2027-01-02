//! Files that a command hands over by content. Whoever runs it opens them and sends them open through
//! the socket, and the window reads those, never a path: an agent in a sandbox cannot make capy read
//! what the sandbox hides (D57).

use super::Request;
use crate::space_memory::{Attached, MAX_ATTACHED, MAX_ATTACHED_IN_ALL};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::Path;

/// As many as a command may name (`commands.json`).
const MAX_FILES: usize = 10;
const MIB: u64 = 1024 * 1024;

fn paths(request: &Request) -> Vec<&str> {
    if request.command != "remember" {
        return vec![];
    }
    request.args.get("files").and_then(|files| files.as_array()).into_iter().flatten().filter_map(|file| file.as_str()).collect()
}

/// Opens the files that a request names. `within`: only those of this folder, for a caller that may
/// reach more than the agent that asks: a server of MCP runs outside of the sandbox of its agent.
pub fn hold(request: &Request, within: Option<&Path>) -> Result<Vec<File>, String> {
    let paths = paths(request);
    if paths.len() > MAX_FILES {
        return Err(format!("up to {MAX_FILES} files at once"));
    }
    let within = within.filter(|_| !paths.is_empty()).map(project).transpose()?;
    let open = |path: &str| {
        // Without waiting: what was a file may be a pipe now.
        let file = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path).map_err(|e| format!("could not read {path}: {e}"))?;
        if !file.metadata().is_ok_and(|meta| meta.is_file()) {
            return Err(format!("{path} is not a file"));
        }
        if let Some(folder) = &within {
            // Of what was opened: the path may lead to another place by now.
            let real = std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).map_err(|e| format!("could not read {path}: {e}"))?;
            if !real.starts_with(folder) {
                return Err(format!("{path} is not in {}, and this tool only takes files from there: copy it there, or run capy ui remember in your shell", folder.display()));
            }
        }
        Ok(file)
    };
    paths.into_iter().map(open).collect()
}

/// The real folder of a project. The one of the user has much more than a project.
fn project(folder: &Path) -> Result<std::path::PathBuf, String> {
    let real = std::fs::canonicalize(folder).map_err(|e| format!("could not read {}: {e}", folder.display()))?;
    let home = std::env::var_os("HOME").and_then(|home| std::fs::canonicalize(home).ok());
    if home.is_none_or(|home| home.starts_with(&real)) {
        return Err(format!("this tool only takes files of a project, and it runs in {}: run capy ui remember in your shell", real.display()));
    }
    Ok(real)
}

/// What the files of a request say.
pub fn read_held(request: &Request, files: &[File]) -> Result<Vec<Attached>, String> {
    let paths = paths(request);
    if paths.len() != files.len() {
        return Err("the files did not arrive: the capy of this command may be older, so update it".into());
    }
    let mut left = MAX_ATTACHED_IN_ALL;
    let read = |(path, file): (&str, &File)| {
        let failed = |e: io::Error| format!("could not read {path}: {e}");
        let meta = file.metadata().map_err(failed)?;
        if !meta.is_file() {
            return Err(format!("{path} is not a file"));
        }
        if meta.len() > MAX_ATTACHED {
            return Err(format!("{path} has {} MB, and a file of the memory takes up to {} MB", meta.len().div_ceil(MIB), MAX_ATTACHED / MIB));
        }
        left = left.checked_sub(meta.len()).ok_or(format!("the files have more than {} MB in all", MAX_ATTACHED_IN_ALL / MIB))?;
        // With the descriptor that arrived: one that was not opened to read fails here.
        let mut bytes = vec![0; meta.len() as usize];
        file.read_exact_at(&mut bytes, 0).map_err(failed)?;
        Ok(Attached { path: path.into(), bytes })
    };
    paths.into_iter().zip(files).map(read).collect()
}

/// Room for the descriptors of [`MAX_FILES`], aligned as the kernel wants it.
type Room = [u64; 8];
const FDS_BYTES: usize = MAX_FILES * size_of::<RawFd>();

fn message(part: &mut libc::iovec, room: &mut Room, room_bytes: usize) -> libc::msghdr {
    // SAFETY: a message with everything in zero is valid and empty.
    let mut message: libc::msghdr = unsafe { std::mem::zeroed() };
    message.msg_iov = part;
    message.msg_iovlen = 1;
    message.msg_control = room.as_mut_ptr().cast();
    message.msg_controllen = room_bytes as _;
    message
}

/// Sends the start of a request with its files. `start` is short enough to go whole.
pub fn send_start(stream: &UnixStream, start: &[u8], files: &[File]) -> io::Result<()> {
    let fds: Vec<RawFd> = files.iter().map(AsRawFd::as_raw_fd).collect();
    if fds.is_empty() {
        return io::Write::write_all(&mut &*stream, start);
    }
    if fds.len() > MAX_FILES {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let bytes = size_of_val(fds.as_slice()) as u32;
    let mut room: Room = [0; 8];
    let mut part = libc::iovec { iov_base: start.as_ptr().cast_mut().cast(), iov_len: start.len() };
    // SAFETY: only a sum.
    let space = unsafe { libc::CMSG_SPACE(bytes) } as usize;
    assert!(space <= size_of::<Room>());
    let message = message(&mut part, &mut room, space);
    // SAFETY: `room` has space for a header and `bytes` of descriptors, and everything that the
    // message points to lives until sendmsg ends. sendmsg does not write in `start`.
    let sent = unsafe {
        let header = libc::CMSG_FIRSTHDR(&message);
        (*header).cmsg_level = libc::SOL_SOCKET;
        (*header).cmsg_type = libc::SCM_RIGHTS;
        (*header).cmsg_len = libc::CMSG_LEN(bytes) as _;
        std::ptr::copy_nonoverlapping(fds.as_ptr().cast::<u8>(), libc::CMSG_DATA(header), bytes as usize);
        libc::sendmsg(stream.as_raw_fd(), &message, libc::MSG_NOSIGNAL)
    };
    match usize::try_from(sent) {
        Ok(sent) if sent == start.len() => Ok(()),
        Ok(_) => Err(io::ErrorKind::WriteZero.into()),
        Err(_) => Err(io::Error::last_os_error()),
    }
}

/// Fills `start` with the first bytes of a request, and gives the files that came with them.
pub fn receive_start(stream: &UnixStream, start: &mut [u8]) -> io::Result<Vec<File>> {
    let mut files = Vec::new();
    let mut at = 0;
    while at < start.len() {
        let mut room: Room = [0; 8];
        let mut part = libc::iovec { iov_base: start[at..].as_mut_ptr().cast(), iov_len: start.len() - at };
        // SAFETY: only a sum.
        let space = unsafe { libc::CMSG_SPACE(FDS_BYTES as u32) } as usize;
        assert!(space <= size_of::<Room>());
        let mut message = message(&mut part, &mut room, space);
        // SAFETY: the message points to `start` and `room`, which live until the end of this turn.
        let got = unsafe { libc::recvmsg(stream.as_raw_fd(), &mut message, libc::MSG_CMSG_CLOEXEC) };
        let Ok(got) = usize::try_from(got) else {
            match io::Error::last_os_error() {
                e if e.kind() == io::ErrorKind::Interrupted => continue,
                e => return Err(e),
            }
        };
        // SAFETY: the kernel filled the headers; each descriptor is new, and only this owns it.
        unsafe {
            let mut header = libc::CMSG_FIRSTHDR(&message);
            while !header.is_null() {
                if (*header).cmsg_level == libc::SOL_SOCKET && (*header).cmsg_type == libc::SCM_RIGHTS {
                    let count = ((*header).cmsg_len as usize - libc::CMSG_LEN(0) as usize) / size_of::<RawFd>();
                    let fds = libc::CMSG_DATA(header).cast::<RawFd>();
                    files.extend((0..count).map(|n| File::from(OwnedFd::from_raw_fd(fds.add(n).read_unaligned()))));
                }
                header = libc::CMSG_NXTHDR(&message, header);
            }
        }
        if got == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        at += got;
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};

    fn request(paths: &[&str]) -> Request {
        serde_json::from_value(json!({ "v": 1, "command": "remember", "args": { "files": paths } })).unwrap()
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("capy-held-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::canonicalize(dir).unwrap()
    }

    #[test]
    fn the_files_travel_open_and_the_rest_of_the_request_follows() {
        let dir = folder("travel");
        let paths: Vec<String> = (0..MAX_FILES).map(|n| dir.join(format!("{n}.png")).display().to_string()).collect();
        paths.iter().for_each(|path| std::fs::write(path, path).unwrap());
        let asked = request(&paths.iter().map(String::as_str).collect::<Vec<_>>());
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        let files = hold(&asked, None).unwrap();
        send_start(&ours, b"ctl ", &files).unwrap();
        (&ours).write_all(b"rest").unwrap();
        drop((files, ours));
        // What the paths lead to now does not matter.
        paths.iter().for_each(|path| std::fs::write(format!("{path}.new"), "other").and_then(|()| std::fs::rename(format!("{path}.new"), path)).unwrap());
        let mut start = [0; 4];
        let got = receive_start(&theirs, &mut start).unwrap();
        let mut rest = String::new();
        theirs.read_to_string(&mut rest).unwrap();
        assert_eq!((&start, rest.as_str()), (b"ctl ", "rest"));
        let read = read_held(&asked, &got).unwrap();
        assert!(read.iter().zip(&paths).all(|(file, path)| file.path == *path && file.bytes == path.as_bytes()));
        assert!(read_held(&asked, &[]).is_err_and(|why| why.contains("did not arrive")), "a path alone is not enough");

        let (ours, theirs) = UnixStream::pair().unwrap();
        send_start(&ours, b"ct", &[]).unwrap();
        drop(ours);
        assert!(receive_start(&theirs, &mut start).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_what_is_open_to_read_is_read() {
        let dir = folder("flags");
        let path = dir.join("a.png").display().to_string();
        std::fs::write(&path, b"picture").unwrap();
        for flags in [libc::O_PATH, libc::O_WRONLY] {
            let text = std::ffi::CString::new(path.as_str()).unwrap();
            // SAFETY: a valid string that ends in zero; the descriptor is new and only `file` owns it.
            let file = unsafe { File::from_raw_fd(libc::open(text.as_ptr(), flags)) };
            assert!(read_held(&request(&[&path]), &[file]).is_err_and(|why| why.contains("could not read")));
        }
        assert!(hold(&request(&["/nothing/here"]), None).is_err() && hold(&request(&[dir.to_str().unwrap()]), None).is_err());
        let large = dir.join("large.bin").display().to_string();
        File::create(&large).unwrap().set_len(MAX_ATTACHED + 1).unwrap();
        let asked = request(&[&large]);
        assert!(read_held(&asked, &hold(&asked, None).unwrap()).is_err_and(|why| why.contains("takes up to")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_server_of_mcp_only_opens_files_of_its_project() {
        let dir = folder("within");
        let project = dir.join("project");
        std::fs::create_dir(&project).unwrap();
        let (own, secret, link) = (project.join("a.png"), dir.join("secret"), project.join("link"));
        std::fs::write(&own, "a").unwrap();
        std::fs::write(&secret, "s").unwrap();
        std::os::unix::fs::symlink(&secret, &link).unwrap();
        let held = |path: &Path| hold(&request(&[path.to_str().unwrap()]), Some(&project));
        assert!(held(&own).is_ok());
        for outside in [&secret, &link, &project.join("../secret")] {
            assert!(held(outside).is_err_and(|why| why.contains("only takes files from there")), "{}", outside.display());
        }
        assert!(hold(&request(&[own.to_str().unwrap()]), Some(Path::new("/"))).is_err_and(|why| why.contains("files of a project")));
        assert!(hold(&request(&[]), Some(Path::new("/"))).unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
