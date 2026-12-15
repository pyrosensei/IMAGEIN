//! Exercise the actual image session without a window. One thread of control,
//! blocking on completion events. Repeated cycles never reuse a destination.
use imagein::{
    Format, Request,
    jobs::{Session, Stage},
};
use std::{
    env, fs,
    io::Write,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

#[repr(C)]
#[derive(Default)]
struct Memory {
    cb: u32,
    faults: u32,
    max_ws: usize,
    ws: usize,
    quotas: [usize; 4],
    commit: usize,
    peak_commit: usize,
    private: usize,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut std::ffi::c_void;
    fn K32GetProcessMemoryInfo(process: *mut std::ffi::c_void, out: *mut Memory, size: u32) -> i32;
    fn GetProcessTimes(
        process: *mut std::ffi::c_void,
        created: *mut u64,
        exit: *mut u64,
        kernel: *mut u64,
        user: *mut u64,
    ) -> i32;
}
fn counters() -> (Memory, f64) {
    let mut m = Memory {
        cb: std::mem::size_of::<Memory>() as u32,
        ..Default::default()
    };
    let (mut created, mut exit, mut kernel, mut user) = (0, 0, 0, 0);
    // SAFETY: the functions synchronously populate initialized process counters
    // and four 8-byte FILETIME buffers for this process only.
    unsafe {
        let h = GetCurrentProcess();
        assert_ne!(K32GetProcessMemoryInfo(h, &mut m, m.cb), 0);
        assert_ne!(
            GetProcessTimes(h, &mut created, &mut exit, &mut kernel, &mut user),
            0
        );
    }
    (m, (kernel + user) as f64 / 10000.0)
}
fn wait(s: &mut Session, events: &mpsc::Receiver<()>) -> Result<(), String> {
    while matches!(s.stage, Stage::Reading | Stage::Preparing | Stage::Saving) {
        events
            .recv_timeout(Duration::from_secs(45))
            .map_err(|_| "timeout")?;
        s.poll();
    }
    if let Some(error) = &s.error {
        return Err(error.clone());
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() < 3 {
        return Err("lifetime NEW-DIR IMAGE KB [CYCLES] [--keep] [--jpg]".into());
    }
    let dir = PathBuf::from(&args[0]);
    let image = std::path::absolute(&args[1])?;
    let kb = args[2].parse::<usize>()?;
    let cycles = args
        .get(3)
        .map(|v| v.parse::<u32>())
        .transpose()?
        .unwrap_or(1);
    let r = Request {
        ceiling: kb * 1000,
        keep: args.iter().any(|s| s == "--keep"),
        format: args.iter().any(|s| s == "--jpg").then_some(Format::Jpg),
        ..Default::default()
    };
    fs::create_dir(&dir)?;
    let mut out = fs::File::create_new(dir.join("lifetime.csv"))?;
    writeln!(
        out,
        "cycle,stage,elapsed_ms,cpu_ms,ws_mib,private_mib,peak_ws_mib,peak_commit_mib,bytes"
    )?;
    let t = Instant::now();
    let mut mark = |i: u32, stage: &str, bytes: usize| {
        let (m, cpu) = counters();
        let mib = |v: usize| v as f64 / 1048576.0;
        writeln!(
            out,
            "{i},{stage},{:.3},{cpu:.3},{:.3},{:.3},{:.3},{:.3},{bytes}",
            t.elapsed().as_secs_f64() * 1000.0,
            mib(m.ws),
            mib(m.private),
            mib(m.max_ws),
            mib(m.peak_commit)
        )
        .unwrap()
    };
    let (send, receive) = mpsc::channel();
    let mut s = Session::new(move || {
        let _ = send.send(());
    });
    mark(0, "waiting", 0);
    for i in 1..=cycles {
        s.open(Ok(image.clone()));
        s.edit(Ok(r));
        wait(&mut s, &receive)?;
        assert_eq!(s.stage, Stage::Ready);
        let proof = s.proof.as_ref().unwrap();
        let bytes = proof.size;
        assert!(bytes < r.ceiling);
        let dest = dir.join(format!("result-{i}.{}", proof.format.ext()));
        let original = proof.original;
        mark(i, "prepared", bytes);
        s.save((!original).then_some(dest));
        wait(&mut s, &receive)?;
        assert_eq!(s.stage, Stage::Saved);
        mark(i, "saved", bytes);
    }
    s.open(Ok(image));
    s.edit(Ok(r));
    while s.stage == Stage::Reading {
        receive.recv_timeout(Duration::from_secs(20))?;
        s.poll();
    }
    // Give the worker a chance to enter the decoder before cancelling.
    std::thread::sleep(Duration::from_millis(12));
    drop(s);
    mark(cycles, "cancelled", 0);
    Ok(())
}
