fn main() {
    if let Err(error) = panta_build::emit_validation_environment() {
        eprintln!("panta-tests build script 失败：{error}");
        std::process::exit(1);
    }
}
