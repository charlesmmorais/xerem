fn main() {
    // Sem isto, o Cargo não recompila quando só o linker.ld muda.
    println!("cargo:rerun-if-changed=linker.ld");
}
