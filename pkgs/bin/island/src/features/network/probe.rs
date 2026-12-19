//! How long the network takes to answer: an echo to an address, and a DNS lookup, timed. Pings go
//! out through an unprivileged ICMP socket, which Linux allows to the groups in
//! `net.ipv4.ping_group_range`.

#![forbid(unsafe_code)]

use std::{
    mem::MaybeUninit,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use rustix::{
    io::Errno,
    net::{
        self, AddressFamily, RecvFlags, SendFlags, SocketFlags, SocketType, ipproto,
        sockopt::{Timeout, set_socket_timeout},
    },
};

const ECHO_REQUEST: u8 = 8;
const ECHO_REPLY: u8 = 0;
const PAYLOAD: &[u8] = b"island network";
const DNS_PORT: u16 = 53;

fn checksum(bytes: &[u8]) -> u16 {
    let mut sum: u32 = bytes
        .chunks(2)
        .map(|pair| u32::from(u16::from_be_bytes([pair[0], *pair.get(1).unwrap_or(&0)])))
        .sum();
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

/// An echo request; the kernel sets its identifier for a ping socket.
pub fn echo(sequence: u16) -> Vec<u8> {
    let mut packet = vec![ECHO_REQUEST, 0, 0, 0, 0, 0];
    packet.extend_from_slice(&sequence.to_be_bytes());
    packet.extend_from_slice(PAYLOAD);
    let sum = checksum(&packet);
    packet[2..4].copy_from_slice(&sum.to_be_bytes());
    packet
}

/// Whether `packet` answers the echo numbered `sequence`.
pub fn is_reply(packet: &[u8], sequence: u16) -> bool {
    packet.len() >= 8 && packet[0] == ECHO_REPLY && packet[6..8] == sequence.to_be_bytes()
}

fn socket_timeout(timeout: Duration) -> Option<Duration> {
    // Reject overflow rather than letting the socket option saturate.
    const MAX: Duration = Duration::new(libc::time_t::MAX as u64, 999_999_000);
    if timeout.is_zero() || timeout > MAX {
        return None;
    }
    let micros = timeout.subsec_nanos().div_ceil(1_000);
    Some(Duration::new(timeout.as_secs(), micros * 1_000))
}

fn compute_deadline(started: Instant, timeout: Duration) -> Option<Instant> {
    socket_timeout(timeout)?;
    started.checked_add(timeout)
}

fn remaining_budget(deadline: Instant, now: Instant) -> Option<Duration> {
    socket_timeout(deadline.checked_duration_since(now)?)
}

/// Milliseconds until `address` answered, or `None` when it did not within `timeout`.
pub fn ping(address: Ipv4Addr, sequence: u16, timeout: Duration) -> Option<f32> {
    let started = Instant::now();
    let deadline = compute_deadline(started, timeout)?;
    let fd = net::socket_with(
        AddressFamily::INET,
        SocketType::DGRAM,
        SocketFlags::CLOEXEC,
        Some(ipproto::ICMP),
    )
    .ok()?;
    let packet = echo(sequence);
    let to = SocketAddrV4::new(address, 0);
    loop {
        let remaining = remaining_budget(deadline, Instant::now())?;
        set_socket_timeout(&fd, Timeout::Send, Some(remaining)).ok()?;
        match net::sendto(&fd, &packet, SendFlags::empty(), &to) {
            Ok(_) => break,
            Err(Errno::INTR) => continue,
            Err(_) => return None,
        }
    }
    let mut buffer = [MaybeUninit::<u8>::uninit(); 256];
    loop {
        let remaining = remaining_budget(deadline, Instant::now())?;
        set_socket_timeout(&fd, Timeout::Recv, Some(remaining)).ok()?;
        let reply = match net::recv(&fd, &mut buffer, RecvFlags::empty()) {
            Ok(((reply, _), _)) => reply,
            Err(Errno::INTR) => continue,
            Err(_) => return None,
        };
        if is_reply(reply, sequence) {
            return Some(started.elapsed().as_secs_f32() * 1000.0);
        }
    }
}

/// A query for the A record of `name`.
pub fn query(id: u16, name: &str) -> Vec<u8> {
    let mut packet = Vec::with_capacity(32);
    packet.extend_from_slice(&id.to_be_bytes());
    // Recursion desired, one question.
    packet.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.split('.').filter(|label| !label.is_empty()) {
        packet.push(label.len().min(63) as u8);
        packet.extend_from_slice(&label.as_bytes()[..label.len().min(63)]);
    }
    packet.extend_from_slice(&[0, 0, 1, 0, 1]);
    packet
}

/// Milliseconds until `server` answered a lookup of `name`.
pub fn lookup(server: Ipv4Addr, name: &str, timeout: Duration) -> Option<f32> {
    let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))).ok()?;
    socket.set_read_timeout(Some(timeout)).ok()?;
    socket.connect(SocketAddr::from((server, DNS_PORT))).ok()?;
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos() as u16);
    let started = Instant::now();
    socket.send(&query(id, name)).ok()?;
    let mut buffer = [0u8; 512];
    while started.elapsed() < timeout {
        let read = socket.recv(&mut buffer).ok()?;
        if read >= 2 && buffer[..2] == id.to_be_bytes() {
            return Some(started.elapsed().as_secs_f32() * 1000.0);
        }
    }
    None
}

#[cfg(test)]
#[path = "probe_test.rs"]
mod tests;
