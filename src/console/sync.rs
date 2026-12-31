use std::time::{Duration, Instant};

use laravel::console::{Console, command};

use crate::services::gate;

/// Send the settings to the gate.
#[command("bogtrap:sync")]
async fn sync(
    /// Seconds to keep trying while the gate starts.
    #[arg(long, default_value_t = 0)]
    wait: u64,
    console: &mut Console,
) -> laravel::Result<()> {
    let start = Instant::now();
    while let Err(error) = sync_once().await {
        if start.elapsed().as_secs() >= wait {
            return Err(error);
        }
        laravel::task::sleep(Duration::from_secs(1)).await;
    }
    console.success("The gate is up to date.");
    Ok(())
}

pub async fn sync_once() -> laravel::Result<()> {
    gate::send_policy().await
}
