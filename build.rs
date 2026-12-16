fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=awakening.proto");
    prost_build::compile_protos(&["awakening.proto"], &["."])
}
