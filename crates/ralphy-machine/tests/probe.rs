//! The one live probe of the native reads. A person runs it on each system:
//! `cargo test -p ralphy-machine --test probe -- --ignored --nocapture`.
//! Later reads extend this test; they do not add another ignored one.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::time::Duration;

use ralphy_machine::{describe, Parts, Reader};

#[test]
#[ignore = "reads the live machine; a person runs it on Windows, Linux and macOS"]
fn a_live_reading_has_cpu_and_memory() {
    let machine = describe();
    println!("{machine:?}");
    let cpus = machine.logical_cpus.expect("the number of logical CPUs");
    let total = machine.memory_total.expect("the physical memory");
    assert!(cpus > 0 && total > 0, "{machine:?}");

    let parts = Parts {
        cpu: true,
        memory: true,
    };
    let mut reader = Reader::new();
    let first = reader.read(parts);
    println!("{first:?}");
    std::thread::sleep(Duration::from_secs(1));
    let second = reader.read(parts);
    println!("{second:?}");

    let cpu = second.cpu.expect("the CPU times");
    let busy = cpu.busy.expect("a busy share after one second");
    assert!((0.0..=100.0).contains(&busy), "{cpu:?}");
    assert!(!cpu.cores.is_empty(), "{cpu:?}");
    for core in &cpu.cores {
        let share = core.expect("a share for each core");
        assert!((0.0..=100.0).contains(&share), "{cpu:?}");
    }
    let memory = second.memory.expect("the memory");
    assert!(memory.used > 0 && memory.used <= memory.total, "{memory:?}");
    assert_eq!(memory.total, total, "describe and read give one total");
    let has_commit_or_swap = memory.commit.is_some() || memory.swap.is_some();
    assert!(has_commit_or_swap, "{memory:?}");
    assert!(
        second.at_ms > first.at_ms,
        "{} then {}",
        first.at_ms,
        second.at_ms
    );

    // The idle cost: one read every 5 s, as the daemon does it.
    let calls: u32 = 1_000;
    let started = std::time::Instant::now();
    for _ in 0..calls {
        std::hint::black_box(reader.read(parts));
    }
    let mean = started.elapsed() / calls;
    let share = mean.as_secs_f64() / 5.0 * 100.0;
    println!(
        "mean read of cpu and memory over {calls} calls: {mean:?}; \
         share of one core at one read per 5 s: {share:.4} %"
    );
}
