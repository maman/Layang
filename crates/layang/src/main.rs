use layang::engine_heap::EngineAlloc;

#[global_allocator]
static GLOBAL: EngineAlloc = EngineAlloc;

fn main() {
    eprintln!("layang: the Qt app is not part of this prototype; run the `probe` binary");
}
