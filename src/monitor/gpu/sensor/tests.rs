use super::*;
use std::{
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    process::{Child, Command, Stdio},
};
use windows_sys::Win32::{
    Foundation::WAIT_OBJECT_0,
    System::Threading::{
        CREATE_NO_WINDOW, OpenProcess, SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject,
    },
};

#[test]
fn packet_keeps_both_channels_and_explicit_unavailable() {
    let sample = Reading {
        temperature_c: None,
        policy: [Some(0), Some(1)],
        target_pct: [None, Some(30)],
        indicated_pct: [Some(0), None],
    };
    assert_eq!(decode(encode(&sample)), Some(sample));
    assert_eq!(
        decode(encode(&Reading::default())),
        Some(Reading::default())
    );
    assert!(decode(READY).is_none());
    let mut wrong = encode(&Reading::default());
    wrong[3] += 1;
    assert!(decode(wrong).is_none());
    let mut input = vec![SAMPLE; (MAX_SAMPLES + WARMUP + 2) as usize];
    input[0] = HELLO;
    let mut output = Vec::new();
    serve(input.as_slice(), &mut output, || Reading::default).unwrap();
    assert_eq!(output.len(), READY.len() * (input.len() - 1));
}

#[test]
fn child_fixture() {
    let Ok(mode) = std::env::var("PRISME_SENSOR_TEST_PEER") else {
        return;
    };
    // The test harness prints to stdout; only the fixture protocol uses stderr.
    serve(io::stdin().lock(), io::stderr().lock(), move || {
        if mode == "start" {
            thread::sleep(Duration::from_secs(10));
        }
        move || {
            if mode == "sample" {
                thread::sleep(Duration::from_secs(10));
            }
            Reading::default()
        }
    })
    .unwrap();
}

pub(super) fn peer(mode: &str) -> (Child, OwnedHandle) {
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "monitor::gpu::sensor::tests::child_fixture",
            "--nocapture",
        ])
        .env("PRISME_SENSOR_TEST_PEER", mode)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // SAFETY: observation-only handle to our child, retained past Link drop.
    let exited = unsafe { OpenProcess(SYNCHRONIZATION_SYNCHRONIZE, 0, child.id()) };
    assert!(!exited.is_null());
    (child, unsafe { OwnedHandle::from_raw_handle(exited) })
}

#[test]
fn real_child_exits_after_completion_or_either_timeout() {
    for mode in ["start", "sample", "ok"] {
        let (child, exited) = peer(mode);
        let startup = if mode == "start" {
            Duration::from_millis(200)
        } else {
            Duration::from_secs(3)
        };
        let link = transport::Link::connect(child, |p| p.stderr.take(), Instant::now() + startup);
        if mode == "start" {
            assert_eq!(link.err().unwrap().kind(), io::ErrorKind::TimedOut);
        } else {
            let mut sensor = transport::test_sensor(link.unwrap());
            if mode == "sample" {
                let r = sensor.sample_with_budget(Duration::from_millis(200));
                assert_eq!(r.unwrap_err().kind(), io::ErrorKind::TimedOut);
                assert_eq!(
                    sensor.sample().unwrap_err().kind(),
                    io::ErrorKind::BrokenPipe
                );
            } else {
                assert_eq!(sensor.sample().unwrap(), Reading::default());
                assert_eq!(sensor.sample().unwrap(), Reading::default());
            }
        }
        assert_eq!(
            unsafe { WaitForSingleObject(exited.as_raw_handle(), 0) },
            WAIT_OBJECT_0,
            "{mode}"
        );
    }
}
