fn main() {
    println!("cargo:rerun-if-env-changed=YASOMI_UPDATE_PUBLIC_KEY");
    slint_build::compile("ui/app-window.slint").expect("compile native Yasomi interface");
}
