// meper — Windows-native intelligent terminal multiplexer.
// Thin entrypoint. All logic lives in the library crate.

fn main() -> anyhow::Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(meper::run())
}
