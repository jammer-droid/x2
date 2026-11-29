//! proto/x2.proto에서 서버(Rust)와 Unity(C#) 메시지 코드를 생성한다 (docs/adr/0003).
//! 사용: cargo run -p protogen

use std::fs;
use std::path::Path;
use std::process::Command;

fn main() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.join("../..");
    let proto_dir = here.join("proto");
    let schema = proto_dir.join("x2.proto");
    let rust_out = root.join("src/proto");
    let cs_out = root.join("client/x2-visualizer/Assets/Scripts/Proto");
    fs::create_dir_all(&rust_out).unwrap();
    fs::create_dir_all(&cs_out).unwrap();

    let protoc = protoc_bin_vendored::protoc_bin_path().unwrap();

    prost_build::Config::new()
        .protoc_executable(&protoc)
        .out_dir(&rust_out)
        .compile_protos(&[&schema], &[&proto_dir])
        .unwrap();

    let status = Command::new(&protoc)
        .arg("-I")
        .arg(&proto_dir)
        .arg(format!("--csharp_out={}", cs_out.display()))
        .arg(&schema)
        .status()
        .unwrap();
    assert!(status.success(), "protoc --csharp_out failed");
}
