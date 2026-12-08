//! Shared execution primitives used by both `yams` and `yams-service`.

#![warn(missing_docs)]

use std::io;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use thiserror::Error;
use yams_protocol::peer::{SystemPeerCredentials, validate_peer_with};
use yams_protocol::{
    Accepted, COMPLETION_TIMEOUT, Completed, FrameReader, MAX_RESPONSE_BYTES, Message,
    ProtocolError, Rejected, Request, decode_response, exchange_request_with_deadline,
};

/// Failures from a completed service exchange.
#[derive(Debug, Error)]
pub enum IpcError {
    /// Transport failed.
    #[error("service I/O failed: {0}")]
    Io(#[from] io::Error),
    /// Protocol framing or decode failed.
    #[error("{0}")]
    Protocol(#[from] ProtocolError),
    /// Peer credentials were rejected.
    #[error("service peer rejected: {0}")]
    Peer(#[from] yams_protocol::peer::PeerError),
    /// The service refused the request before acceptance.
    #[error("service rejected request ({code}): {message}")]
    Rejected {
        /// Machine-readable refusal.
        code: String,
        /// Human-readable detail.
        message: String,
    },
    /// The first response was not an acceptance.
    #[error("service did not accept request")]
    NotAccepted,
    /// Completion request id did not match the acceptance.
    #[error("service completion request ID did not match")]
    RequestIdMismatch,
}

/// Connects a Unix socket without blocking past `deadline`.
///
/// The socket is created close-on-exec, switched to nonblocking for the
/// connect handshake, and restored to blocking mode before returning.
pub fn connect_unix_with_deadline(path: &Path, deadline: Instant) -> io::Result<UnixStream> {
    let address = rustix::net::SocketAddrUnix::new(path).map_err(io::Error::from)?;
    let socket = rustix::net::socket(
        rustix::net::AddressFamily::UNIX,
        rustix::net::SocketType::STREAM,
        None,
    )
    .map_err(io::Error::from)?;
    rustix::io::fcntl_setfd(&socket, rustix::io::FdFlags::CLOEXEC).map_err(io::Error::from)?;
    rustix::io::ioctl_fionbio(&socket, true).map_err(io::Error::from)?;
    let result = match rustix::net::connect(&socket, &address) {
        Ok(()) => Ok(()),
        Err(Errno::INPROGRESS | Errno::WOULDBLOCK) => loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "timed out connecting to service socket",
                ));
            }
            let timeout = Timespec {
                tv_sec: remaining.as_secs().try_into().unwrap_or(i64::MAX),
                tv_nsec: remaining.subsec_nanos().into(),
            };
            let mut descriptors = [PollFd::new(&socket, PollFlags::OUT)];
            match poll(&mut descriptors, Some(&timeout)) {
                Ok(0) => {
                    break Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "timed out connecting to service socket",
                    ));
                }
                Ok(_) => match rustix::net::sockopt::socket_error(&socket) {
                    Ok(Ok(())) => break Ok(()),
                    Ok(Err(error)) => break Err(io::Error::from(error)),
                    Err(error) => break Err(io::Error::from(error)),
                },
                Err(Errno::INTR) => {}
                Err(error) => break Err(io::Error::from(error)),
            }
        },
        Err(error) => Err(io::Error::from(error)),
    };
    let restore = rustix::io::ioctl_fionbio(&socket, false).map_err(io::Error::from);
    match (result, restore) {
        (Ok(()), Ok(())) => Ok(UnixStream::from(socket)),
        (Err(error), _) | (Ok(()), Err(error)) => Err(error),
    }
}

/// Connect, admit, and wait for one bounded completion.
pub fn connect(path: &Path, request: Request, timeout: Duration) -> Result<Completed, IpcError> {
    let deadline = Instant::now() + timeout;
    let mut stream = connect_unix_with_deadline(path, deadline)?;
    validate_peer_with(&stream, &SystemPeerCredentials)?;
    let response = exchange_request_with_deadline(&mut stream, &request, deadline)?;
    let request_id = match response {
        Message::Accepted(Accepted { request_id }) => request_id,
        Message::Rejected(Rejected { code, message }) => {
            return Err(IpcError::Rejected { code, message });
        }
        _ => return Err(IpcError::NotAccepted),
    };
    match receive_completion(&mut stream, Instant::now() + COMPLETION_TIMEOUT)? {
        Message::Completed(completed) if completed.request_id == request_id => Ok(completed),
        Message::Completed(_) => Err(IpcError::RequestIdMismatch),
        _ => Err(IpcError::NotAccepted),
    }
}

/// Read one bounded response frame from a connected Unix stream before `deadline`.
pub fn receive_completion(
    stream: &mut UnixStream,
    deadline: Instant,
) -> Result<Message, ProtocolError> {
    use std::io::Read;

    stream
        .set_nonblocking(true)
        .map_err(|error| ProtocolError::Io(error.kind()))?;
    let mut reader = FrameReader::new(MAX_RESPONSE_BYTES);
    let mut buffer = [0_u8; 8 * 1024];
    loop {
        if let Some(frame) = reader.frame() {
            let message = decode_response(frame);
            let _ = stream.set_nonblocking(false);
            return message;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            let _ = stream.set_nonblocking(false);
            return Err(ProtocolError::FrameDeadlineExceeded);
        }
        let timeout = Timespec {
            tv_sec: remaining.as_secs().try_into().unwrap_or(i64::MAX),
            tv_nsec: remaining.subsec_nanos().into(),
        };
        let mut descriptors = [PollFd::new(&*stream, PollFlags::IN)];
        match poll(&mut descriptors, Some(&timeout)) {
            Ok(0) => {
                let _ = stream.set_nonblocking(false);
                return Err(ProtocolError::FrameDeadlineExceeded);
            }
            Ok(_) => {
                let wanted = reader.want().min(buffer.len());
                match stream.read(&mut buffer[..wanted]) {
                    Ok(0) => {
                        let _ = stream.set_nonblocking(false);
                        return Err(ProtocolError::TruncatedFrame);
                    }
                    Ok(count) => {
                        if let Err(error) = reader.feed(&buffer[..count]) {
                            let _ = stream.set_nonblocking(false);
                            return Err(error);
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                    Err(error) => {
                        let _ = stream.set_nonblocking(false);
                        return Err(ProtocolError::Io(error.kind()));
                    }
                }
            }
            Err(Errno::INTR) => {}
            Err(error) => {
                let _ = stream.set_nonblocking(false);
                return Err(ProtocolError::Io(io::Error::from(error).kind()));
            }
        }
    }
}
