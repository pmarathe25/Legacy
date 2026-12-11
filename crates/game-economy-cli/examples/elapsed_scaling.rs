//! Compare the same elapsed world across worker pools, excluding loading and reporting.
use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRun, CoreRunEvent};
use rayon::ThreadPoolBuilder;
use std::fs::File;
use std::hash::{DefaultHasher, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Outcome {
    state: u64,
    events: u64,
    event_count: usize,
}

struct Timing {
    wall: Duration,
    cpu: Option<Duration>,
}

#[cfg(windows)]
fn process_cpu() -> Option<Duration> {
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn GetProcessTimes(
            process: *mut c_void,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }

    let mut creation = FileTime::default();
    let mut exit = FileTime::default();
    let mut kernel = FileTime::default();
    let mut user = FileTime::default();
    // The current-process pseudo handle and four initialized FILETIME outputs
    // satisfy the API's requirements. The pseudo handle requires no close.
    let valid = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    let ticks = |time: FileTime| (u64::from(time.high) << 32) | u64::from(time.low);
    (valid != 0).then(|| {
        Duration::from_nanos(
            ticks(kernel)
                .saturating_add(ticks(user))
                .saturating_mul(100),
        )
    })
}

#[cfg(not(windows))]
fn process_cpu() -> Option<Duration> {
    None
}

#[derive(Clone, Copy, Debug)]
enum Read {
    None,
    Person,
    Snapshot,
}

impl Read {
    fn observe(self, host: &CoreHost, person: Option<u64>) {
        match self {
            Self::None => (),
            Self::Person => {
                std::hint::black_box(person.and_then(|id| host.core().person(id)));
            }
            Self::Snapshot => {
                std::hint::black_box(host.snapshot());
            }
        }
    }
}

fn sample(
    opening: &CoreHostSnapshot,
    duration: u64,
    step_millis: u64,
    retain_preparation: bool,
    read: Read,
) -> Result<(Timing, Outcome), String> {
    let mut host = CoreHost::resume(opening.clone())?;
    let person = opening.core.people.first().map(|person| person.id);
    let (elapsed, observations) = if retain_preparation {
        host.observe_continuously(&[], |stepper| {
            observe(duration, step_millis, |duration| {
                let result = stepper.advance(duration)?;
                match read {
                    Read::None => (),
                    Read::Person => {
                        std::hint::black_box(person.and_then(|id| stepper.person(id)));
                    }
                    Read::Snapshot => {
                        std::hint::black_box(stepper.snapshot());
                    }
                }
                Ok(result)
            })
        })?
    } else {
        observe(duration, step_millis, |duration| {
            let result = host.advance_continuous(duration, &[])?;
            read.observe(&host, person);
            Ok(result)
        })?
    };
    let saved = serde_json::to_vec(&host.snapshot()).map_err(|error| error.to_string())?;
    let hash = |bytes: &[u8]| {
        let mut hash = DefaultHasher::new();
        hash.write(bytes);
        hash.finish()
    };
    Ok((
        elapsed,
        Outcome {
            state: hash(&saved),
            events: hash(format!("{observations:?}").as_bytes()),
            event_count: observations.len(),
        },
    ))
}

fn observe(
    duration: u64,
    step_millis: u64,
    mut advance: impl FnMut(u64) -> Result<CoreRun, String>,
) -> Result<(Timing, Vec<CoreRunEvent>), String> {
    let mut remaining = duration;
    let mut observations = Vec::new();
    let before_cpu = process_cpu();
    let start = Instant::now();
    while remaining > 0 {
        let requested = remaining.min(step_millis);
        let run = advance(requested)?;
        if let Some(error) = run.failure {
            return Err(error);
        }
        if run.elapsed_millis != requested {
            return Err("world stopped before advancing the requested duration".into());
        }
        remaining -= requested;
        observations.extend(run.events);
    }
    let wall = start.elapsed();
    let cpu = process_cpu()
        .zip(before_cpu)
        .and_then(|(now, before)| now.checked_sub(before));
    Ok((Timing { wall, cpu }, observations))
}

fn main() -> Result<(), String> {
    let usage = "usage: elapsed_scaling SCENARIO HOURS REPEATS [POPULATION_PROFILE]\n       elapsed_scaling --checkpoint FILE HOURS REPEATS";
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let (values, population, checkpoint) = match arguments.as_slice() {
        [flag, values @ ..] if flag == "--checkpoint" && values.len() == 3 => (values, None, true),
        [_, _, _] => (arguments.as_slice(), None, false),
        [values @ .., profile] if values.len() == 3 => (values, Some(Path::new(profile)), false),
        _ => return Err(usage.into()),
    };
    let number = |index: usize| -> Result<u64, String> {
        values[index]
            .to_str()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|&number| number > 0)
            .ok_or_else(|| usage.into())
    };
    let duration = number(1)?
        .checked_mul(3_600_000)
        .ok_or("duration overflow")?;
    let repeats = number(2)?;
    let step_millis =
        std::env::var_os("LEGACY_BENCH_ADVANCE_MILLIS").map_or(Ok(60_000), |value| {
            value
                .to_str()
                .and_then(|value| value.parse::<u64>().ok())
                .filter(|&value| value > 0)
                .ok_or("invalid LEGACY_BENCH_ADVANCE_MILLIS")
        })?;
    let read = match std::env::var("LEGACY_BENCH_READ")
        .as_deref()
        .unwrap_or("none")
    {
        "none" => Read::None,
        "person" => Read::Person,
        "snapshot" => Read::Snapshot,
        _ => return Err("LEGACY_BENCH_READ must be none, person, or snapshot".into()),
    };
    let retain_preparation = std::env::var_os("LEGACY_BENCH_REPLAN").is_none();
    let workers_available = std::thread::available_parallelism().map_or(1, usize::from);
    let worker_counts = if let Some(value) = std::env::var_os("LEGACY_BENCH_WORKERS") {
        let count = value
            .to_str()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|&count| (1..=workers_available).contains(&count))
            .ok_or("LEGACY_BENCH_WORKERS must be a positive available worker count")?;
        vec![count]
    } else {
        [1, 2, 4, 6, 8]
            .into_iter()
            .filter(|&count| count <= workers_available)
            .collect()
    };
    let mut measurements = worker_counts
        .into_iter()
        .map(|workers| {
            let pool = ThreadPoolBuilder::new()
                .num_threads(workers)
                .thread_name(move |index| format!("legacy-replay-{workers}-{index}"))
                .build()
                .map_err(|error| error.to_string())?;
            Ok::<_, String>((workers, pool, Vec::new()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let source = Path::new(&values[0]);
    let opening = measurements[0].1.install(|| {
        let mut host = if checkpoint {
            let file = File::open(source).map_err(|error| error.to_string())?;
            let snapshot = serde_json::from_reader(std::io::BufReader::new(file))
                .map_err(|error| error.to_string())?;
            CoreHost::resume(snapshot)?
        } else {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
            game_economy_cli::core_scenario_with_options(
                source,
                &root.join("content"),
                None,
                population,
            )?
        };
        host.detach_player_control()?;
        Ok::<_, String>(host.snapshot())
    })?;
    let mut expected = None;
    let mut first = None;
    println!(
        "source={:?} checkpoint={checkpoint} population_profile={population:?} physical_quantum_millis={} decision_period_millis={:?} seed={}",
        source.canonicalize().map_err(|error| error.to_string())?,
        opening.core.physical.tick_millis,
        opening
            .schedule
            .as_ref()
            .map(|schedule| schedule.period_millis),
        opening.core.seed,
    );
    println!(
        "people={} duration_millis={duration} advance_millis={step_millis} repeats={repeats} retain_preparation={retain_preparation} read={read:?}",
        opening.core.people.len()
    );
    #[cfg(feature = "profile")]
    let mut phases = vec![
        std::collections::BTreeMap::<_, game_diagnostics::Measurement>::new();
        measurements.len()
    ];

    for round in 0..repeats {
        for offset in 0..measurements.len() {
            let index =
                (offset + (round % measurements.len() as u64) as usize) % measurements.len();
            let (workers, pool, timings) = &mut measurements[index];
            let started = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since_epoch| since_epoch.as_millis());
            #[cfg(feature = "profile")]
            let profile_before = game_diagnostics::snapshot();
            let (elapsed, outcome) = pool.install(|| {
                if rayon::current_num_threads() != *workers {
                    return Err(format!(
                        "replay entered an unexpected pool at {workers} workers"
                    ));
                }
                sample(&opening, duration, step_millis, retain_preparation, read)
            })?;
            if outcome != *expected.get_or_insert(outcome) {
                return Err(format!("simulation diverged at {workers} workers"));
            }
            #[cfg(feature = "profile")]
            for (key, after) in game_diagnostics::snapshot() {
                let before = profile_before.get(key);
                let total = phases[index].entry(key).or_default();
                total.calls += after.calls - before.map_or(0, |row| row.calls);
                total.nanoseconds += after.nanoseconds - before.map_or(0, |row| row.nanoseconds);
            }
            let cpu = elapsed.cpu.map_or_else(
                || "unavailable".into(),
                |cpu| format!("{:.3}", cpu.as_secs_f64() * 1000.0),
            );
            println!(
                "sample_workers={workers} round={} position={} started_unix_ms={started} wall_ms={:.3} cpu_ms={cpu}",
                round + 1,
                offset + 1,
                elapsed.wall.as_secs_f64() * 1000.0,
            );
            timings.push(elapsed);
        }
    }

    #[cfg(feature = "profile")]
    let mut phases = phases.into_iter();
    for (workers, _, mut timings) in measurements {
        timings.sort_unstable_by_key(|timing| timing.wall);
        let upper = timings.len() / 2;
        let lower = (timings.len() - 1) / 2;
        let median = (timings[lower].wall.as_secs_f64() + timings[upper].wall.as_secs_f64()) / 2.0;
        let baseline = *first.get_or_insert(median);
        let outcome = expected.expect("positive repeat count");
        println!(
            "workers={workers} median_ms={:.3} min_ms={:.3} max_ms={:.3} speedup={:.2} events={} state={:016x} stream={:016x}",
            median * 1000.0,
            timings[0].wall.as_secs_f64() * 1000.0,
            timings[timings.len() - 1].wall.as_secs_f64() * 1000.0,
            baseline / median,
            outcome.event_count,
            outcome.state,
            outcome.events,
        );
        let mut cpu: Vec<_> = timings.iter().filter_map(|timing| timing.cpu).collect();
        cpu.sort_unstable();
        if cpu.len() == timings.len() && median > 0.0 {
            let median_cpu = (cpu[lower].as_secs_f64() + cpu[upper].as_secs_f64()) / 2.0;
            let mut effective_cores: Vec<_> = timings
                .iter()
                .filter_map(|timing| {
                    let wall = timing.wall.as_secs_f64();
                    let cpu = timing.cpu?;
                    (wall > 0.0).then(|| cpu.as_secs_f64() / wall)
                })
                .collect();
            effective_cores.sort_unstable_by(f64::total_cmp);
            println!("workers={workers} median_cpu_ms={:.3}", median_cpu * 1000.0);
            if effective_cores.len() == timings.len() {
                println!(
                    "workers={workers} median_effective_cores={:.2}",
                    (effective_cores[lower] + effective_cores[upper]) / 2.0,
                );
            }
        }
        #[cfg(feature = "profile")]
        for (key, total) in phases.next().expect("phase measurements for this pool") {
            println!(
                "workers={workers} phase={key} count={} ns={}",
                total.calls, total.nanoseconds
            );
        }
    }
    Ok(())
}
