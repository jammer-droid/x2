use bytes::Bytes;
use std::io::Read;
use std::net::TcpListener;
use tokio::io;
use x2::net::tcp;

#[tokio::main]
async fn main() -> io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:8080")?;

    println!("server listening on {}", listener.local_addr()?);

    while let (mut stream, addr) = listener.accept()? {
        tokio::spawn(async move {
            let mut recv_buf = [0u8; 1024];
            while let Ok(len) = stream.read(&mut recv_buf) {
                if len == 0 {
                    println!("connection closed");
                    break;
                }
                let recv = String::from_utf8_lossy(&recv_buf);
                println!("[{addr}] received: {}", recv);
            }
        });
    }

    Ok(())
}
