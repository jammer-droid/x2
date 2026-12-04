//! proto/의 스키마에서 서버(Rust)와 Unity(C#) 메시지 코드를 생성한다 (docs/adr/0003).
//! 사용: cargo run -p protogen

use std::fs;
use std::path::Path;
use std::process::Command;

fn main() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.join("../..");
    let proto_dir = here.join("proto");
    // x2.proto는 월드 계층, 나머지는 게임마다 하나다(docs/adr/0009).
    let schemas = [
        proto_dir.join("x2.proto"),
        proto_dir.join("visualizer.proto"),
    ];
    let rust_out = root.join("src/proto");
    let cs_out = root.join("client/x2-visualizer/Assets/Scripts/Proto");
    fs::create_dir_all(&rust_out).unwrap();
    fs::create_dir_all(&cs_out).unwrap();

    let protoc = protoc_bin_vendored::protoc_bin_path().unwrap();

    prost_build::Config::new()
        .protoc_executable(&protoc)
        .out_dir(&rust_out)
        // bytes 필드를 Bytes로 받아, 받은 payload에서 복사 없이 잘라 쓴다.
        .bytes(["."])
        .compile_protos(&schemas, &[&proto_dir])
        .unwrap();

    let status = Command::new(&protoc)
        .arg("-I")
        .arg(&proto_dir)
        .arg(format!("--csharp_out={}", cs_out.display()))
        .args(&schemas)
        .status()
        .unwrap();
    assert!(status.success(), "protoc --csharp_out failed");
}
