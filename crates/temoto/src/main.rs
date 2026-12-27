use clap::Parser as _;
use temoto::cli::{self, Arguments};
use tracing_subscriber::EnvFilter;

/// Drawing libraries warn about harmless things in icons and drivers.
const LOG: &str = "info,usvg=error,resvg=error,tiny_skia=error,winit=error,wgpu_core=error,\
                   wgpu_hal=error,iced_wgpu=warn,iced_winit=warn";

fn main() -> anyhow::Result<()> {
    let arguments = Arguments::parse();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(LOG));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    cli::run(arguments)
}
