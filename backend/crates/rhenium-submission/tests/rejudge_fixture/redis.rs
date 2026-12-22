use super::TestResult;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
};

pub(super) async fn isolated_address(url: &str) -> TestResult<String> {
    let address = url
        .strip_prefix("redis://")
        .ok_or("use redis://127.0.0.1:<disposable-port>")?
        .trim_end_matches('/');
    let socket: std::net::SocketAddr = address.parse()?;
    if !socket.ip().is_loopback() || socket.port() == 6379 {
        return Err("use a disposable Redis server on a non-default loopback port".into());
    }
    if command(address, &["GET", "block1a:isolated-fixture"]).await? != b"ready" {
        return Err("disposable Redis must have block1a:isolated-fixture set to ready".into());
    }
    Ok(address.to_owned())
}

pub(super) async fn command(address: &str, args: &[&str]) -> TestResult<Vec<u8>> {
    let mut stream = BufReader::new(TcpStream::connect(address).await?);
    let mut request = format!("*{}\r\n", args.len());
    for arg in args {
        request.push_str(&format!("${}\r\n{arg}\r\n", arg.len()));
    }
    stream.write_all(request.as_bytes()).await?;
    let mut line = String::new();
    stream.read_line(&mut line).await?;
    if let Some(size) = line.strip_prefix('$') {
        if let Ok(size) = size.trim_end().parse::<usize>() {
            let mut value = vec![0; size];
            stream.read_exact(&mut value).await?;
            return Ok(value);
        }
        return Ok(Vec::new());
    }
    if line.starts_with('+') || line.starts_with(':') {
        return Ok(line[1..].trim_end().as_bytes().to_vec());
    }
    Err(format!("fixture Redis command failed: {line}").into())
}
