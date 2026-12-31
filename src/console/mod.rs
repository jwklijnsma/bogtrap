mod prune;
mod sync;
mod user;

use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.call(sync::sync_once).every_minute();
    schedule.call(prune::prune).daily();
}
