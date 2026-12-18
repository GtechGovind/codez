//! Builds the index of a folder and searches it, to see what the agent gets.
//!
//! cargo run --example index -- FOLDER "query one" "query two"

use std::{env, time::Instant};

use codez_backend::project::{Project, map::map, search::search};

fn main() -> anyhow::Result<()> {
    let mut args = env::args().skip(1);
    let folder = std::path::absolute(args.next().unwrap_or_else(|| ".".into()))?;
    let queries: Vec<String> = args.collect();
    let store = env::temp_dir().join("codez-index-example");
    let project = Project::new(&folder, &store);

    let started = Instant::now();
    let refreshed = project.refresh()?;
    println!("refresh: {refreshed:?} in {:?}", started.elapsed());
    let started = Instant::now();
    let refreshed = project.refresh()?;
    println!("refresh again: {refreshed:?} in {:?}", started.elapsed());

    let map = project.with_fresh(|index| map(index))?.unwrap_or_default();
    println!("\n--- map: {} chars, about {} tokens ---\n{map}", map.len(), map.len() / 4);
    if !queries.is_empty() {
        let started = Instant::now();
        let found = project.with_fresh(|index| search(index, &queries, None))?.unwrap_or_default();
        println!("--- search in {:?} ---\n{found}", started.elapsed());
    }
    Ok(())
}
