//! The Windows GPU rules on PDH values, and on values recorded in
//! `tests/fixtures/gpu/windows/` (PIDs and adapter ids made up, values kept).

use super::*;

const LUID: &str = "luid_0x00000000_0x0000A1B2";

fn engine(pid: u32, eng: u32, kind: &str, value: f64) -> (String, f64) {
    (
        format!("pid_{pid}_{LUID}_phys_0_eng_{eng}_engtype_{kind}"),
        value,
    )
}

fn engines_only(engines: Vec<(String, f64)>) -> Counters {
    Counters {
        engines: Ok(engines),
        memory: Ok(Vec::new()),
    }
}

#[test]
fn an_adapter_is_as_busy_as_its_busiest_engine_type() {
    let counters = engines_only(vec![
        engine(10, 0, "3D", 40.0),
        engine(20, 0, "3D", 15.0),
        engine(30, 4, "Copy", 30.0),
    ]);

    let gpus = gpus(&counters, &[]);

    let busy: Vec<Known<f64>> = gpus.iter().map(|gpu| gpu.busy).collect();
    assert_eq!(busy, vec![Ok(55.0)], "{gpus:?}");
}

#[test]
fn a_malformed_pdh_instance_is_skipped() {
    let counters = Counters {
        engines: Ok(vec![
            ("_Total".to_owned(), 99.0),
            ("pid_7_phys_0_eng_0_engtype_3D".to_owned(), 99.0),
            (format!("{LUID}_phys_0_eng_0_engtype_3D"), 99.0),
            (
                "pid_x_luid_0x00000000_0x0000A1B2_phys_0_eng_0_engtype_3D".to_owned(),
                99.0,
            ),
            engine(10, 0, "3D", 20.0),
        ]),
        memory: Ok(vec![
            ("phys_0".to_owned(), 7),
            (format!("{LUID}_phys_0"), 1024),
        ]),
    };

    let gpus = gpus(&counters, &[]);

    let read: Vec<(Known<f64>, Known<u64>)> =
        gpus.iter().map(|gpu| (gpu.busy, gpu.memory_used)).collect();
    assert_eq!(read, vec![(Ok(20.0), Ok(1024))], "{gpus:?}");
}

#[test]
fn a_process_gpu_is_its_busiest_engine() {
    let engines = vec![engine(10, 0, "3D", 40.0), engine(10, 4, "Copy", 5.0)];

    let shares = process_gpu(&engines);

    assert_eq!(shares, HashMap::from([(10, 40.0)]));
}

fn recorded<T: std::str::FromStr>(text: &str) -> Vec<(String, T)> {
    text.lines()
        .filter_map(|line| {
            let (instance, value) = line.split_once('\t')?;
            Some((instance.to_owned(), value.parse().ok()?))
        })
        .collect()
}

#[test]
fn recorded_pdh_values_give_each_adapter() {
    let engines = include_str!("../../tests/fixtures/gpu/windows/engines.tsv");
    let memory = include_str!("../../tests/fixtures/gpu/windows/memory.tsv");
    let counters = Counters {
        engines: Ok(recorded(engines)),
        memory: Ok(recorded(memory)),
    };
    assert_eq!(counters.engines.as_ref().map(Vec::len), Ok(819));

    let every = gpus(&counters, &[]);
    let used: Vec<(&str, Known<u64>)> = every
        .iter()
        .map(|gpu| (gpu.name.as_str(), gpu.memory_used))
        .collect();
    assert_eq!(used, vec![("GPU 0", Ok(2_416_107_520)), ("GPU 1", Ok(0))]);

    let adapters = [
        Adapter {
            luid: Luid(0xA1B2),
            name: "A graphics card".to_owned(),
            memory_total: Ok(12 << 30),
            software: false,
        },
        Adapter {
            luid: Luid(0xC3D4),
            name: "A software renderer".to_owned(),
            memory_total: Ok(0),
            software: true,
        },
    ];
    let shown = gpus(&counters, &adapters);
    let named: Vec<(&str, Known<u64>, Known<u64>)> = shown
        .iter()
        .map(|gpu| (gpu.name.as_str(), gpu.memory_used, gpu.memory_total))
        .collect();
    assert_eq!(
        named,
        vec![("A graphics card", Ok(2_416_107_520), Ok(12 << 30))]
    );
}

#[test]
fn a_sample_carries_the_process_gpu_of_the_same_engine_values() {
    let engines = include_str!("../../tests/fixtures/gpu/windows/engines.tsv");
    let counters = Counters {
        engines: Ok(recorded(engines)),
        memory: Err(Unknown::Failed),
    };

    let read = sample(&counters, &[]);

    let processes = read.processes.expect("PDH gave the engine values");
    let mut busy: Vec<u32> = processes
        .iter()
        .filter(|(_, share)| **share > 0.0)
        .map(|(pid, _)| *pid)
        .collect();
    busy.sort_unstable();
    assert_eq!(busy, vec![1164, 1168, 1192], "{processes:?}");
    assert_eq!(read.gpus.gpus.len(), 2, "{:?}", read.gpus);

    let unread = Counters {
        engines: Err(Unknown::TimedOut),
        memory: Err(Unknown::TimedOut),
    };
    assert_eq!(sample(&unread, &[]).processes, None);
}
