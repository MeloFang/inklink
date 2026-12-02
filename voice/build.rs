// 链接库清单：voice.exe 用到的系统库。
// RegGetValueW 在 advapi32（注册表读 NotesDir）；winmm 由 windows-sys 的 feature 管。
fn main() {
    println!("cargo:rustc-link-lib=dylib=advapi32");
}
