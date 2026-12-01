fn main() {
    let p = whisper_rs::WhisperContextParameters::default();
    println!("use_gpu={}", p.use_gpu);
}
