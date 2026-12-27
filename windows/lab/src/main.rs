//! 只在测试用的虚拟机里跑。登录后启动，所以它开的程序就在桌面上，和人双击打开的一样。
//! 每个连接做一件事，第一行说做什么：
//!   put 路径 长度      后面跟着内容
//!   get 路径           回长度，再回内容
//!   run 参数…          开一个程序，两头接上。回的每一段前面有一个字节的种类和四个字节的长度：1 输出，2 错误，0 结束码
//!   leave 参数…        开了就不管，回进程号
//! 一行里的几项用制表符隔开。路径前可以带 KEY=VALUE 形式的环境变量，以 “--” 结束。
#![windows_subsystem = "windows"]
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::{fs, io, thread};

fn main() -> io::Result<()> {
    let door = TcpListener::bind("0.0.0.0:7700")?;
    for caller in door.incoming().flatten() {
        thread::spawn(move || {
            if let Err(e) = serve(&caller) { let _ = writeln!(&caller, "error {e}"); }
        });
    }
    Ok(())
}

fn serve(link: &TcpStream) -> io::Result<()> {
    link.set_nodelay(true)?;
    let mut read = BufReader::new(link.try_clone()?);
    let mut line = String::new();
    read.read_line(&mut line)?;
    let parts: Vec<&str> = line.trim_end_matches(['\r', '\n']).split('\t').collect();
    match parts[0] {
        "put" => {
            let mut data = vec![0; parts[2].parse().map_err(io::Error::other)?];
            read.read_exact(&mut data)?;
            if let Some(folder) = std::path::Path::new(parts[1]).parent() { fs::create_dir_all(folder)?; }
            fs::write(parts[1], data)?;
            writeln!(&*link, "ok")
        }
        "get" => {
            let data = fs::read(parts[1])?;
            writeln!(&*link, "{}", data.len())?;
            (&*link).write_all(&data)
        }
        "leave" => writeln!(&*link, "{}", command(&parts[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?.id()),
        "run" => run(link, read, command(&parts[1..]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?),
        other => writeln!(&*link, "error 不认识 {other}"),
    }
}

fn command(parts: &[&str]) -> Command {
    let split = parts.iter().position(|p| *p == "--");
    let (env, args) = split.map_or((&[][..], parts), |i| (&parts[..i], &parts[i + 1..]));
    let mut c = Command::new(args[0]);
    c.args(&args[1..]).envs(env.iter().filter_map(|e| e.split_once('=')));
    c
}

fn run(link: &TcpStream, mut read: BufReader<TcpStream>, mut child: Child) -> io::Result<()> {
    let out = Arc::new(Mutex::new(link.try_clone()?));
    let send = |out: &Mutex<TcpStream>, kind: u8, data: &[u8]| {
        let mut o = out.lock().unwrap();
        o.write_all(&[kind]).and_then(|()| o.write_all(&(data.len() as u32).to_le_bytes())).and_then(|()| o.write_all(data))
    };
    let mut pumps = vec![];
    let streams: [(u8, Box<dyn Read + Send>); 2] = [(1, Box::new(child.stdout.take().unwrap())), (2, Box::new(child.stderr.take().unwrap()))];
    for (kind, mut from) in streams {
        let out = out.clone();
        pumps.push(thread::spawn(move || {
            let mut buf = [0; 16384];
            while let Ok(n @ 1..) = from.read(&mut buf) { if send(&out, kind, &buf[..n]).is_err() { break; } }
        }));
    }
    let mut stdin = child.stdin.take();
    let child = Arc::new(Mutex::new(child));
    let owner = child.clone();
    // 那头断开了，这边开的程序也跟着结束，不留在桌面上
    thread::spawn(move || {
        let mut buf = [0; 16384];
        while let Ok(n @ 1..) = read.read(&mut buf) {
            let Some(pipe) = stdin.as_mut() else { continue };
            if pipe.write_all(&buf[..n]).and_then(|()| pipe.flush()).is_err() { stdin = None; }
        }
        drop(stdin.take());
        thread::sleep(std::time::Duration::from_secs(3));
        let _ = owner.lock().unwrap().kill();
    });
    let code = loop {
        if let Some(s) = child.lock().unwrap().try_wait()? { break s.code().unwrap_or(-1); }
        thread::sleep(std::time::Duration::from_millis(5));
    };
    for p in pumps { let _ = p.join(); }
    send(&out, 0, &code.to_le_bytes())
}
