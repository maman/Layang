use layang::engine_heap::EngineAlloc;

#[global_allocator]
static GLOBAL: EngineAlloc = EngineAlloc;

fn main() -> std::process::ExitCode {
    layang::gmail::cli()
}
