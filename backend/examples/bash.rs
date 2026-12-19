//! Try the bash tool by hand, seeing exactly what the AI would see:
//!
//! ```text
//! cargo run --example bash -- "ls -la"
//! cargo run --example bash -- "sleep 30" 2      # killed after 2 seconds
//! ```

use std::{env, time::Duration};

use anyhow::{Context, Result};
use codez_backend::{
    domain::Settings,
    tools::bash::{Bash, Control},
};
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let command = args.next().context("usage: bash <command> [timeout in seconds]")?;
    let time_limit = match args.next() {
        Some(seconds) => Some(Duration::from_secs(seconds.parse()?)),
        None => None,
    };

    let bash = Bash::new(&env::current_dir()?, &Settings::default(), Default::default())?;
    let output_file = env::temp_dir().join("codez-bash-example.txt");
    let control = Control { on_output: &|_| {}, stop: &CancellationToken::new() };
    let result = bash.run(&command, time_limit, &output_file, &control).await?;
    println!("{}", result.to_text());
    Ok(())
}
