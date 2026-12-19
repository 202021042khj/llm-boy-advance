//! Live discovery on this machine (loopback only): `cargo run --example lba_discover`
#[tokio::main]
async fn main() {
    let targets = lba_bridge::discovery::default_targets();
    let t0 = std::time::Instant::now();
    let res = lba_bridge::discovery::scan(&targets).await;
    for r in &res {
        match &r.found {
            Some(d) => println!("{:<16} {:>8.1?}  FOUND {} needs_key={} default_model={:?} models={}", r.addr, r.elapsed, d.kind.label(), d.needs_key, d.default_model, d.models.len()),
            None => println!("{:<16} {:>8.1?}  closed/unknown", r.addr, r.elapsed),
        }
    }
    println!("targets={} (all loopback: {}) total={:?}", targets.len(), targets.iter().all(|t| t.ip().is_loopback()), t0.elapsed());
}
