# Sourced by the packaging scripts: portable CPU code for the speech and notes engines.
#
# whisper.cpp and llama.cpp default to -march=native, which tunes the engines to the build
# machine and can crash them on older processors (an Apple M5 build on an M1, or a CI server's
# AVX-512 on a desktop). We pin a baseline instead:
#   x86-64: AVX2, FMA, F16C and BMI2 (every Intel Mac that runs macOS 13; Intel 2013+ and AMD
#           2015+ PCs). The app checks for AVX2 before starting an engine.
#   arm64:  the compiler's default for Apple silicon (M1 and later).
# Neither engine's build script rebuilds when these change, so a stamp file remembers the
# flags each target directory was built with and the engines are cleaned when they differ.
#
#   engine_cpu_env <x86_64|aarch64> [cargo target triple] [target dir]
engine_cpu_env() {
  local arch=$1 triple=${2:-} dir=${3:-target}
  export GGML_NATIVE=OFF
  if [ "$arch" = x86_64 ]; then
    export GGML_AVX=ON GGML_AVX2=ON GGML_FMA=ON GGML_F16C=ON GGML_BMI2=ON
  else
    unset GGML_AVX GGML_AVX2 GGML_FMA GGML_F16C GGML_BMI2
  fi
  local flags="native=OFF avx=${GGML_AVX:-} avx2=${GGML_AVX2:-} fma=${GGML_FMA:-} f16c=${GGML_F16C:-} bmi2=${GGML_BMI2:-}"
  local stamp="$dir/engine-cpu-${triple:-host}.txt"
  if [ "$(cat "$stamp" 2>/dev/null)" != "$flags" ]; then
    CARGO_TARGET_DIR=$dir cargo clean --release ${triple:+--target "$triple"} -p whisper-rs-sys -p llama-cpp-sys-2 2>/dev/null || true
    mkdir -p "$dir" && echo "$flags" > "$stamp"
  fi
}
