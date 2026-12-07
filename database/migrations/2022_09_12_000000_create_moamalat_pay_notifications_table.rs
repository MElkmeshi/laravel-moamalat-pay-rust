use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("moamalat_pay_notifications", |table| {
            table.id();
            for column in crate::NOTIFICATION_FIELDS {
                table.string(column).length(190).nullable();
            }
            table.json("request").nullable();
            table.string("ip").length(190).nullable();
            table.boolean("verified");
            table.timestamps();
            table
                .index(["verified", "NetworkReference", "MerchantReference", "MerchantId", "TerminalId"])
                .name("verified_networkRef_merchantRef_mid_tid");
        })
        .await
}
