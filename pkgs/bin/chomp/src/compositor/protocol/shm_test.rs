use super::CaptureShm;
use crate::capture::buffer::{CapturedImage, PixelFormat};
use nix::errno::Errno;
use nix::fcntl::{FcntlArg, SealFlag, fcntl};
use nix::unistd::{Whence, dup, ftruncate, lseek, write};
use std::time::{Duration, Instant};

#[test]
fn capture_storage_rejects_nonpositive_pool_sizes() {
    assert!(CaptureShm::new(0).is_err());
    assert!(CaptureShm::new(-1).is_err());
}

#[test]
fn fixed_size_capture_survives_fd_close_and_thread_handoff() {
    let storage = CaptureShm::new(12).unwrap();
    assert_eq!(ftruncate(&storage.fd, 11), Err(Errno::EPERM));
    assert_eq!(ftruncate(&storage.fd, 13), Err(Errno::EPERM));
    let data = [1, 2, 3, 0, 4, 5, 6, 0, 99, 99, 99, 99];
    assert_eq!(write(&storage.fd, &data).unwrap(), data.len());

    let writer = dup(&storage.fd).unwrap();
    lseek(&writer, 0, Whence::SeekSet).unwrap();
    let pixels = storage
        .into_pixels(Instant::now() + Duration::from_secs(1), || {
            panic!("An unshared capture should not need a Wayland sync")
        })
        .unwrap();
    assert_eq!(write(&writer, &[0]), Err(Errno::EPERM));
    assert_eq!(
        fcntl(&writer, FcntlArg::F_ADD_SEALS(SealFlag::F_SEAL_WRITE)),
        Err(Errno::EPERM)
    );
    drop(writer);
    assert_eq!(pixels.len(), data.len());
    let image = CapturedImage::new(pixels, 2, 1, 12, PixelFormat::Xrgb8888).unwrap();
    let rgba = std::thread::spawn(move || image.to_rgba()).join().unwrap();
    assert_eq!(rgba, [3, 2, 1, 255, 6, 5, 4, 255]);
}

#[test]
fn capture_rejects_an_outstanding_writable_mapping() {
    let storage = CaptureShm::new(4096).unwrap();
    let mapping = memmap2::MmapOptions::new().map_raw(&storage.fd).unwrap();
    let error = storage
        .into_pixels(Instant::now(), || panic!("Past deadline"))
        .unwrap_err();
    assert_eq!(error.downcast_ref::<Errno>(), Some(&Errno::EBUSY));
    drop(mapping);
}

#[test]
fn sync_alone_does_not_make_a_lingering_mapping_safe() {
    let storage = CaptureShm::new(4).unwrap();
    let mapping = memmap2::MmapOptions::new().map_raw(&storage.fd).unwrap();
    let error = storage
        .into_pixels(Instant::now() + Duration::from_millis(2), || Ok(()))
        .unwrap_err();
    assert_eq!(error.downcast_ref::<Errno>(), Some(&Errno::EBUSY));
    drop(mapping);
}

#[test]
fn capture_seals_after_the_compositor_releases_its_mapping() {
    let storage = CaptureShm::new(4).unwrap();
    let mapping = memmap2::MmapOptions::new().map_raw(&storage.fd).unwrap();
    assert_eq!(write(&storage.fd, &[1, 2, 3, 4]).unwrap(), 4);
    let pixels = storage
        .into_pixels(Instant::now() + Duration::from_secs(1), || {
            drop(mapping);
            Ok(())
        })
        .unwrap();
    assert_eq!(&pixels[..], &[1, 2, 3, 4]);
}
