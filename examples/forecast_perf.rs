//! Recompute a moving Kestrel forecast each tick. Use --trace to compare
//! every knot, turn, patch and impulse between two builds without Metal.
use astral_explorers::{
    craft::Craft,
    flight::{Flight, Forecast, Maneuver},
};
use std::{hint::black_box, time::Instant};

fn main() -> Result<(), &'static str> {
    const USAGE: &str = "forecast_perf START_SECONDS [--burn] [--trace]";
    let mut args = std::env::args().skip(1);
    let start: usize = args.next().ok_or(USAGE)?.parse().map_err(|_| USAGE)?;
    if start > 60_000 {
        return Err(USAGE);
    }
    let (mut burn, mut trace) = (false, false);
    for arg in args {
        match arg.as_str() {
            "--burn" => burn = true,
            "--trace" => trace = true,
            _ => return Err(USAGE),
        }
    }
    let mut f = Flight::try_new(&Craft::default())?;
    f.set_autopilot(true);
    f.launch();
    for _ in 0..start * 60 {
        f.step(1. / 60.);
    }
    let node = burn.then_some(Maneuver {
        time: f.time + 9.125,
        prograde: 12.,
        normal: -7.,
        radial: 5.,
    });
    let mut forecast = Forecast::default();
    if !trace {
        println!("frame,time_s,step_ns,forecast_ns,samples,patches,nodes,impact_s");
    }
    for tick in 0..390 {
        let begin = Instant::now();
        f.step(1. / 60.);
        let predict = Instant::now();
        f.forecast_into(&mut forecast, node.as_slice());
        black_box(&forecast);
        let cost = predict.elapsed();
        if trace {
            println!(
                "{tick} {:?} {:?} {} {forecast:?}",
                f.sample(),
                f.status,
                f.mass()
            );
            for body in f.debris() {
                println!("  {:?} {}", body.sample(), body.mass());
            }
        } else if tick >= 30 {
            println!(
                "{},{},{},{},{},{},{},{}",
                tick - 30,
                f.time,
                (predict - begin).as_nanos(),
                cost.as_nanos(),
                forecast.samples.len(),
                forecast.patches.len(),
                forecast.nodes.len(),
                forecast.impact.map_or(-1., |s| s.time)
            );
        }
    }
    Ok(())
}
