//! Builds the web process extension (src/web_extension.c) as a shared
//! library. The browser embeds it and installs it at run time.

use std::{env, path::PathBuf};

fn main() {
    let source = "src/web_extension.c";
    println!("cargo:rerun-if-changed={source}");
    let library = pkg_config::Config::new()
        .cargo_metadata(false)
        .probe("webkitgtk-web-process-extension-6.0")
        .expect("webkitgtk-web-process-extension-6.0 development files are required");
    let output = PathBuf::from(env::var("OUT_DIR").unwrap()).join("libnothing-web-extension.so");
    let compiler = cc::Build::new().get_compiler();
    let mut command = compiler.to_command();
    command.args(["-shared", "-fPIC", "-O2", "-Wall", "-Wextra", "-o"]);
    command.arg(&output).arg(source);
    for path in &library.include_paths {
        command.arg("-I").arg(path);
    }
    for (name, value) in &library.defines {
        match value {
            Some(value) => command.arg(format!("-D{name}={value}")),
            None => command.arg(format!("-D{name}")),
        };
    }
    let status = command.status().expect("could not run the C compiler");
    assert!(status.success(), "building {source} failed");
}
