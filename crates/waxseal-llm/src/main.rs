fn main() {
    let b = llama_cpp_2::llama_backend::LlamaBackend::init();
    println!("backend ok: {}", b.is_ok());
}
