use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("settings", |table| {
            table.id();
            table.string("prefix");
            table.boolean("block");
            table.integer("block_hours");
            table.integer("drip_seconds");
            table.boolean("folders");
            table.boolean("secrets");
            table.boolean("token");
            table.boolean("notice");
            table.boolean("login");
            table.text("allow");
            table.text("webhook_url").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("audit_logs", |table| {
            table.id();
            table.string("actor").nullable();
            table.string("action").index();
            table.string("subject").nullable();
            table.string("details").nullable();
            table.string("ip").nullable();
            table.timestamp("created_at").index();
        })
        .await
}
