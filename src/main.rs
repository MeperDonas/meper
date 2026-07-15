// meper — Windows-native intelligent terminal multiplexer.
// Thin entrypoint. All logic lives in the library crate.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    meper::cli::run().await
}
