use std::env;
use std::fs;
use std::path::PathBuf;
use utoipa::OpenApi;

// Only the OpenAPI annotations are used by this binary.
#[allow(dead_code)]
#[path = "../checker_compile.rs"]
mod checker_compile;
#[path = "../openapi.rs"]
mod openapi;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let mut out_path = PathBuf::from("../contracts/openapi.json");

    while let Some(arg) = args.next() {
        if arg == "--out" {
            if let Some(val) = args.next() {
                out_path = PathBuf::from(val);
            }
        }
    }

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let doc = openapi::ApiDoc::openapi().to_pretty_json()?;
    fs::write(&out_path, doc)?;
    println!("Exported OpenAPI schema to {}", out_path.display());
    Ok(())
}
