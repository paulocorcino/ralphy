//! The one live probe of the native reads. A person runs it on each system:
//! `cargo test -p ralphy-machine --test probe -- --ignored --nocapture`.
//! Later reads extend this test; they do not add another ignored one.
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test crate is the test module"
)]

use std::time::{Duration, Instant};

use ralphy_machine::{
    cgroup, describe, gpu, owner, ports, processor, services, uptime, volumes, Disks, MemoryInputs,
    Network, Parts, Reader, System, Unknown,
};

#[test]
#[ignore = "reads the live machine; a person runs it on Windows, Linux and macOS"]
fn a_live_reading_has_cpu_and_memory() {
    let machine = describe();
    println!("{machine:?}");
    let cpus = machine.logical_cpus.expect("the number of logical CPUs");
    let total = machine.memory_total.expect("the physical memory");
    assert!(cpus > 0 && total > 0, "{machine:?}");

    let processor = processor::read();
    println!("{processor:?}");
    let cores = processor.cores.expect("the number of physical cores");
    assert!(cores > 0 && cores <= cpus, "{processor:?}");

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
    let started = Instant::now();
    for _ in 0..calls {
        std::hint::black_box(reader.read(parts));
    }
    let mean = started.elapsed() / calls;
    let share = mean.as_secs_f64() / 5.0 * 100.0;
    println!(
        "mean read of cpu and memory over {calls} calls: {mean:?}; \
         share of one core at one read per 5 s: {share:.4} %"
    );
    let lines = [
        probe_memory_state_on_this_machine(&mut reader),
        probe_local_volumes(),
        probe_disks_on_this_machine(),
        probe_network_on_this_machine(),
        probe_services_on_this_machine(),
        probe_owner_on_this_machine(),
        probe_gpu_on_this_machine(),
        probe_ports_on_this_machine(),
    ];
    for line in lines.iter().flatten() {
        println!("{line}");
    }
    let up = uptime::read();
    println!("{up:?}");
    assert!(up.up_seconds.is_ok_and(|seconds| seconds > 0), "{up:?}");
}

/// The pressure signal and the memory state of one reading, as lines to print.
fn probe_memory_state_on_this_machine(reader: &mut Reader) -> Vec<String> {
    let memory = reader
        .read(Parts {
            cpu: false,
            memory: true,
        })
        .memory
        .expect("the memory");
    let inputs = MemoryInputs::read(memory);
    match System::THIS {
        System::Windows | System::Macos => {
            inputs.pressure.expect("the pressure signal of this system");
        }
        System::Linux => assert!(inputs.pressure.is_err(), "{inputs:?}"),
    }
    let state = inputs.state(None).expect("a memory state");
    let started = Instant::now();
    let pressure = ralphy_machine::pressure();
    let took = started.elapsed();
    vec![
        format!("{inputs:?}"),
        format!("{state:?}"),
        format!("one read of the pressure signal: {pressure:?} in {took:?}"),
    ]
}

/// The local fixed volumes and the time of one list, as lines to print.
fn probe_local_volumes() -> Vec<String> {
    let started = Instant::now();
    let list = volumes::local().expect("the list of volumes");
    let took = started.elapsed();
    assert!(!list.volumes.is_empty(), "{list:?}");
    for volume in &list.volumes {
        assert!(
            volume.total > 0 && volume.free <= volume.total,
            "{volume:?}"
        );
    }
    let names: Vec<String> = Disks::new()
        .read()
        .expect("the disks")
        .into_iter()
        .map(|disk| disk.name)
        .collect();
    for volume in &list.volumes {
        assert!(!volume.disks.is_empty(), "{volume:?}");
        assert!(
            volume.disks.iter().all(|on| names.contains(on)),
            "{volume:?}, {names:?}"
        );
    }
    let mut lines = vec![format!("one list of the local volumes: {took:?}")];
    lines.extend(list.volumes.iter().map(|volume| format!("{volume:?}")));
    lines.push(format!("unreadable: {:?}", list.unreadable));
    lines
}

/// Two readings of the disks one second apart, and the time of the second.
fn probe_disks_on_this_machine() -> Vec<String> {
    let mut disks = Disks::new();
    let first = disks.read().expect("the disks");
    assert!(!first.is_empty(), "{first:?}");
    std::thread::sleep(Duration::from_secs(1));
    let started = Instant::now();
    let second = disks.read().expect("the disks after one second");
    let took = started.elapsed();
    for disk in &second {
        assert!(disk.read_per_second.is_some(), "{disk:?}");
        assert!(disk.size.is_some_and(|size| size > 0), "{disk:?}");
        assert!(disk.written_per_second.is_some(), "{disk:?}");
        match System::THIS {
            System::Macos => assert_eq!(disk.busy, Err(Unknown::NotSupported), "{disk:?}"),
            System::Windows | System::Linux => {
                let busy = disk
                    .busy
                    .expect("a busy time")
                    .expect("a share after one second");
                assert!((0.0..=100.0).contains(&busy), "{disk:?}");
            }
        }
    }
    let mut lines = vec![format!("one read of the disks: {took:?}")];
    lines.extend(second.iter().map(|disk| format!("{disk:?}")));
    lines
}

/// Two readings of the network interfaces one second apart, and the time of the second.
fn probe_network_on_this_machine() -> Vec<String> {
    let mut network = Network::new();
    let first = network.read().expect("the network interfaces");
    assert!(!first.is_empty(), "{first:?}");
    std::thread::sleep(Duration::from_secs(1));
    let started = Instant::now();
    let second = network.read().expect("the interfaces after one second");
    let took = started.elapsed();
    for interface in &second {
        assert!(interface.received_per_second.is_some(), "{interface:?}");
        assert!(interface.sent_per_second.is_some(), "{interface:?}");
    }
    let facts = second.iter().filter_map(|i| i.facts.as_ref());
    assert!(
        facts.clone().any(|f| f.connected && !f.ipv4.is_empty()),
        "{second:?}"
    );
    assert!(facts.clone().any(|f| f.gateway.is_some()), "{second:?}");
    let mut lines = vec![format!("one read of the network interfaces: {took:?}")];
    lines.extend(second.iter().map(|interface| format!("{interface:?}")));
    lines
}

/// The services of this machine and the cgroup of this process, and the time of one read.
fn probe_services_on_this_machine() -> Vec<String> {
    let me = std::process::id();
    let started = Instant::now();
    let services = services::read(&[(me, None)]);
    let took = started.elapsed();
    let holder = cgroup::read(me);
    match System::THIS {
        System::Windows | System::Macos => {
            services.as_ref().expect("the services of this machine");
            assert_eq!(holder, Err(Unknown::NotSupported));
        }
        System::Linux => {
            assert_eq!(services, Err(Unknown::NotSupported));
            holder.as_ref().expect("the cgroup of this process");
        }
    }
    vec![
        format!("one read of the services: {took:?}"),
        format!("{services:?}"),
        format!("the cgroup holder of this process: {holder:?}"),
    ]
}

/// The owner of this process, and of process 1 (4 on Windows), which may be refused.
fn probe_owner_on_this_machine() -> Vec<String> {
    let mine = owner::of(std::process::id()).expect("the owner of this process");
    assert_ne!(mine, "", "a user name or number");
    let system = match System::THIS {
        System::Windows => 4,
        System::Linux | System::Macos => 1,
    };
    vec![format!(
        "the owner of this process: {mine}; of process {system}: {:?}",
        owner::of(system)
    )]
}

/// The GPUs, read twice one second apart, and the time of the first read: it
/// opens the PDH query on Windows, and the sampler's time limit is 1 s.
fn probe_gpu_on_this_machine() -> Vec<String> {
    let started = Instant::now();
    let first = gpu::read();
    let took = started.elapsed();
    std::thread::sleep(Duration::from_secs(1));
    let second = gpu::read();
    match System::THIS {
        System::Windows => {
            assert!(!second.gpus.is_empty(), "{second:?}");
            for gpu in &second.gpus {
                let busy = gpu.busy.expect("a busy share after one second");
                assert!((0.0..=100.0).contains(&busy), "{gpu:?}");
                gpu.memory_used.expect("the memory in use");
            }
        }
        // A Linux machine may have no NVIDIA or AMD GPU; each one it has gives its memory.
        System::Linux => {
            for gpu in &second.gpus {
                let total = gpu.memory_total.expect("the memory of the GPU");
                let used = gpu.memory_used.expect("the memory in use");
                assert!(used <= total, "{gpu:?}");
            }
        }
        // Each accelerator gives its busy share and its memory in use.
        System::Macos => {
            assert!(!second.gpus.is_empty(), "{second:?}");
            for gpu in &second.gpus {
                let busy = gpu.busy.expect("the busy share of the accelerator");
                assert!((0.0..=100.0).contains(&busy), "{gpu:?}");
                gpu.memory_used.expect("the memory in use");
            }
        }
    }
    vec![
        format!("first read of the GPUs: {took:?}; {first:?}"),
        format!("{second:?}"),
    ]
}

/// The listening TCP sockets of this machine, and the time of one read.
fn probe_ports_on_this_machine() -> Vec<String> {
    let started = Instant::now();
    let listeners = ports::read();
    let took = started.elapsed();
    assert_eq!(listeners.cut, None, "{listeners:?}");
    assert!(!listeners.rows.is_empty(), "{listeners:?}");
    if System::THIS == System::Windows {
        let named = listeners.rows.iter().filter(|row| row.service.is_ok());
        assert!(named.count() > 0, "{listeners:?}");
    }
    let mut lines = vec![format!("one read of the listening sockets: {took:?}")];
    lines.extend(listeners.rows.iter().map(|row| format!("{row:?}")));
    lines
}
