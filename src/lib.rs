#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
compile_error!("Shanami requires Windows x64");

pub mod collect;
pub mod model;
pub mod processes;
pub mod sampling;
pub mod windows;
