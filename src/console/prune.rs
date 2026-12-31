use laravel::prelude::*;

use crate::models::AuditLog;

/// Keeps a year of audit log.
pub async fn prune() -> laravel::Result<()> {
    let before = laravel::now() - (365 * 24 * 3600i64).seconds();
    AuditLog::query().filter(AuditLog::created_at.lt(before)).delete().await?;
    Ok(())
}
