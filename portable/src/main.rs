#![windows_subsystem = "windows"]
mod identity;
use serde_json::Value;
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::Command,
    sync::mpsc,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING},
    Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(alg: isize, buf: *mut u8, n: u32, flags: u32) -> i32;
}
fn token() -> Result<String> {
    let mut a = [0u8; 32];
    if unsafe { BCryptGenRandom(0, a.as_mut_ptr(), 32, 2) } != 0 {
        return Err("Windows random provider unavailable".into());
    }
    Ok(a.iter().map(|v| format!("{v:02x}")).collect())
}
fn browser() -> Option<PathBuf> {
    for name in [
        "Microsoft/Edge/Application/msedge.exe",
        "Google/Chrome/Application/chrome.exe",
    ] {
        for base in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Some(d) = env::var_os(base) {
                let p = PathBuf::from(d).join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}
fn answer(s: &mut TcpStream, status: &str, mime: &str, b: &[u8]) -> io::Result<()> {
    write!(s,"HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\nConnection: close\r\n\r\n",b.len())?;
    s.write_all(b)
}
struct Session {
    host: String,
    key: String,
    html: String,
    tx: mpsc::Sender<(Value, mpsc::Sender<Value>)>,
}
fn serve(mut s: TcpStream, a: &Session) -> Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    s.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut r = BufReader::new(&s);
    let mut headers = Vec::new();
    loop {
        let n = 8192usize.saturating_sub(headers.len());
        if n == 0 {
            return Ok(());
        }
        if (&mut r).take(n as u64).read_until(b'\n', &mut headers)? == 0 {
            return Ok(());
        }
        if headers.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let mut lines = std::str::from_utf8(&headers)?.lines();
    let route = lines.next().unwrap_or_default();
    let fields = lines
        .filter_map(|v| v.split_once(':'))
        .map(|(k, v)| (k.to_ascii_lowercase(), v.trim()))
        .collect::<std::collections::HashMap<_, _>>();
    let field = |k: &str| fields.get(k).copied().unwrap_or("");
    if field("host") != a.host {
        return Ok(());
    }
    if route == "GET / HTTP/1.1" {
        return Ok(answer(
            &mut s,
            "200 OK",
            "text/html; charset=utf-8",
            a.html.as_bytes(),
        )?);
    }
    if route != "POST /dispatch HTTP/1.1"
        || field("origin") != format!("http://{}", a.host)
        || field("x-veyr") != a.key
        || field("content-type") != "application/json"
        || fields.contains_key("transfer-encoding")
    {
        return Ok(answer(&mut s, "403 Forbidden", "text/plain", b"Forbidden")?);
    }
    let len = field("content-length").parse::<usize>()?;
    if !(2..=32768).contains(&len) {
        return Ok(());
    }
    let mut bytes = vec![0; len];
    r.read_exact(&mut bytes)?;
    let v: Value = serde_json::from_slice(&bytes)?;
    let (tx, rx) = mpsc::channel();
    a.tx.send((v, tx))?;
    let response = rx.recv_timeout(Duration::from_secs(600))?;
    answer(
        &mut s,
        "200 OK",
        "application/json",
        &serde_json::to_vec(&response)?,
    )?;
    Ok(())
}
/// Veyr's own window: a browser app window titled exactly "Veyr". A normal
/// browser window always adds the browser's name to its title.
fn windows_open() -> Vec<windows::Win32::Foundation::HWND> {
    use windows::Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::*,
    };
    unsafe extern "system" fn visit(w: HWND, l: LPARAM) -> windows::core::BOOL {
        let mut name = [0u16; 64];
        if IsWindowVisible(w).as_bool() {
            let n = GetWindowTextW(w, &mut name).max(0) as usize;
            if String::from_utf16_lossy(&name[..n]) == "Veyr" {
                let n = GetClassNameW(w, &mut name).max(0) as usize;
                if String::from_utf16_lossy(&name[..n]).starts_with("Chrome_WidgetWin") {
                    (*(l.0 as *mut Vec<HWND>)).push(w);
                }
            }
        }
        windows::core::BOOL(1)
    }
    let mut found: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut found as *mut _ as isize));
    }
    found
}
/// Counts the looks at a window. True on the first and the sixth.
fn due(seen: &mut Vec<(isize, u8)>, window: isize) -> bool {
    let at = seen.iter().position(|s| s.0 == window).unwrap_or_else(|| {
        seen.push((window, 0));
        seen.len() - 1
    });
    let looks = &mut seen[at].1;
    *looks = looks.saturating_add(1);
    matches!(*looks, 1 | 6)
}
/// The windows of the game this launcher started.
fn windows_of(pid: u32) -> Vec<windows::Win32::Foundation::HWND> {
    use windows::Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::*,
    };
    unsafe extern "system" fn visit(w: HWND, l: LPARAM) -> windows::core::BOOL {
        let (pid, found) = &mut *(l.0 as *mut (u32, Vec<HWND>));
        let mut id = 0;
        GetWindowThreadProcessId(w, Some(&mut id));
        if id == *pid && IsWindowVisible(w).as_bool() {
            found.push(w);
        }
        windows::core::BOOL(1)
    }
    let mut state = (pid, Vec::new());
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut state as *mut _ as isize));
    }
    state.1
}
fn close_windows() {
    use windows::Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE},
    };
    for w in windows_open() {
        unsafe {
            let _ = PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    let from = Instant::now();
    while !windows_open().is_empty() && from.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(50));
    }
}
fn show(how: windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD) {
    for w in windows_open() {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindowAsync(w, how);
        }
    }
}
fn lock() -> io::Result<fs::File> {
    std::os::windows::fs::OpenOptionsExt::share_mode(
        fs::OpenOptions::new().create(true).write(true),
        0,
    )
    .open("user/desktop.lock")
}
/// What the launcher did and why it ended, for support. One file per start.
struct Journal(Option<fs::File>, Instant);
impl Journal {
    fn note(&mut self, text: &str) {
        if let Some(f) = &mut self.0 {
            let _ = writeln!(f, "{:8.1}s {text}", self.1.elapsed().as_secs_f32());
        }
    }
}
fn run(test: bool) -> Result<()> {
    let session_test = test && env::args().any(|a| a == "--play-check");
    let dir = env::current_exe()?.parent().unwrap().to_path_buf();
    env::set_current_dir(&dir)?;
    fs::create_dir_all("user")?;
    let patience = Duration::from_secs(if env::args().any(|a| a == "--restarted") {
        12
    } else {
        3
    });
    let began = Instant::now();
    let guard = loop {
        match lock() {
            Ok(f) => break f,
            Err(_) if began.elapsed() < patience => thread::sleep(Duration::from_millis(100)),
            // A second start brings the open launcher back instead of failing.
            Err(_) if !windows_open().is_empty() => {
                show(windows::Win32::UI::WindowsAndMessaging::SW_RESTORE);
                for w in windows_open() {
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(w);
                    }
                }
                return Ok(());
            }
            Err(_) => return Err("Veyr is already running or this folder is read-only.".into()),
        }
    };
    let mut journal = Journal(
        if test { None } else { fs::File::create("user/launcher.log").ok() },
        began,
    );
    journal.note(concat!("start ", env!("CARGO_PKG_VERSION")));
    let exe = env::current_exe()?;
    let stamp = |p: &std::path::Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    let built = stamp(&exe);
    if !test {
        let _ = fs::remove_file("Veyr-previous.exe");
        // This process holds the lock, so a window that is still open has lost its program.
        if !windows_open().is_empty() {
            journal.note("closing a window left by an earlier start");
            close_windows();
            // Let that browser finish, or it swallows the window opened below.
            thread::sleep(Duration::from_millis(800));
        }
    }
    let mut state = veyr_core::State::new();
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let host = listener.local_addr()?.to_string();
    let key = token()?;
    let url = format!("http://{host}/#{key}");
    let (tx, rx) = mpsc::channel();
    let doc = include_str!("../../dist/index.html").replace(
        "connect-src ipc: http://ipc.localhost",
        "connect-src 'self'",
    );
    let start = doc.find("function sendMessage(").ok_or("Missing bridge")?;
    let end = doc.find("function languageMenu(").ok_or("Missing UI")?;
    let mut html = format!(
        "{}\n{}\n{}",
        &doc[..start],
        include_str!("../bridge.js"),
        &doc[end..]
    );
    if test {
        html=html.replace("</script>",r#"
 setTimeout(async()=>{try{
  const keep=[pc,installed,structuredClone(cfg)],full=Object.fromEntries(Object.keys(libs).map(k=>[k,true]));
  const fails=[],check=(name,v)=>{if(!v)fails.push(name)};
  document.body.classList.remove('boot');stage=0;
  for(const gpu of ['RTX 2070','RTX 3060 Ti','RTX 4070','RTX 5070']){
   pc={vendor:4318,gpu:'NVIDIA GeForce '+gpu,cpu:'Test CPU',ram:16,vram:8,threads:20,base:30,base2:30};
   installed=full;cfg.scale='dlss';cfg.fg='4x';render();check(gpu,frameNow()==='4x');
   installed={...full,mfg:false,int8:false};render();check(gpu+' locked',frameNow()===({20:'fsr',30:'fsr',40:'2x',50:'4x'})[series()]);
   installed={...full,mfg:false};render();check(gpu+' int8',frameNow()===({20:'4x',30:'4x',40:'2x',50:'4x'})[series()]);
  }
  installed=full;tune(true);check('tune',cfg.cap==='auto'&&cfg.scale==='dlss');
  set('series','Pro');check('pro',cfg.series==='Pro');set('cap','240');check('cap',cap()===240);
  set('textures','Low');check('custom',cfg.preset==='Custom');
  [pc,installed,cfg]=keep;const own=cfg.lang;
  await document.fonts.ready;
  const layouts=[];
  for(const code of Object.keys(names))for(const id in tabs)for(const part of Object.keys(subs[id]||{'':0})){
   cfg.lang=code;go(id,part||undefined);const el=$('canvas'),over=el.scrollWidth-el.clientWidth;
   if(over>1)layouts.push([code,id,part,over]);check(code+' '+id+part,lang===code&&over<=1&&$('pane').textContent.length>20);
  }
  for(const code of Object.keys(names))for(const step of [1,2,3]){
   cfg.lang=code;stage=step;sought=true;render();const over=$('canvas').scrollWidth-$('canvas').clientWidth;check(code+' setup '+step,over<=1&&$('pane').textContent.length>20)}
  stage=0;cfg.lang=own;go('Settings','Graphics');save();
  await sendMessage('verified',{ok:!fails.length&&[...document.fonts].some(f=>f.family.includes('Archivo V')&&f.status==='loaded'),fails,layouts,lang,pc,installed,valid,mode:cfg.preset});
 }catch(e){await sendMessage('verified',{ok:false,error:String(e),stack:e.stack})}},1200);</script>"#)
    }
    if session_test {
        html=html.replace("await sendMessage('verified'", "cfg.windowMode='windowed';cfg.cap='60';save();await sendMessage('verified'").replace("mode:cfg.preset});","mode:cfg.preset});if(!fails.length&&valid)post('play');");
    }
    let session = Arc::new(Session {
        host,
        key,
        html,
        tx,
    });
    thread::spawn(move || {
        let count = Arc::new(AtomicUsize::new(0));
        for socket in listener.incoming().flatten() {
            if count.load(Ordering::Relaxed) >= 16 {
                continue;
            }
            let n = count.clone();
            let a = session.clone();
            n.fetch_add(1, Ordering::Relaxed);
            thread::spawn(move || {
                let _ = serve(socket, &a);
                n.fetch_sub(1, Ordering::Relaxed);
            });
        }
    });
    let app = browser().ok_or("Install Microsoft Edge or Google Chrome to open Veyr.")?;
    let mut cmd = Command::new(app);
    cmd.arg(format!(
        "--user-data-dir={}",
        dir.join("user/browser").display()
    ))
    .args([
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-background-mode",
        "--disable-background-networking",
        "--disable-sync",
        "--disable-extensions",
        "--disable-default-apps",
        "--renderer-process-limit=1",
        "--disable-component-extensions-with-background-pages",
        "--window-size=1240,820",
    ]);
    if test && !session_test {
        cmd.args([
            "--headless",
            "--disable-gpu",
            "--virtual-time-budget=4000",
            "--screenshot=check.png",
        ])
        .arg(url);
    } else {
        if session_test {
            cmd.arg("--window-position=-4000,-4000");
        }
        cmd.arg(format!("--app={url}"));
    }
    let child = cmd.spawn()?;
    let mut last = Instant::now();
    let deadline = Instant::now();
    let mut started = false;
    let mut again = false;
    let mut verified = false;
    let mut release = false;
    let mut minimize: Option<Instant> = None;
    let mut playing = false;
    let mut restart = false;
    let mut looked = Instant::now();
    let icon = identity::Icon::load(&exe);
    let mut named: Vec<(isize, u8)> = Vec::new();
    if session_test {
        fs::write("test-browser.txt", child.id().to_string())?;
    }
    loop {
        if let Ok((v, reply)) = rx.recv_timeout(Duration::from_millis(250)) {
            if !started {
                journal.note("window connected");
            }
            started = true;
            let op = v["op"].as_str().unwrap_or("").to_owned();
            if test && op == "verified" {
                verified = true;
                fs::write("smoke.json", v.to_string())?;
                let _ = reply.send(Value::Null);
                if v["ok"] != true {
                    return Err("UI checks failed".into());
                }
                if !session_test {
                    break;
                }
                continue;
            }
            // A fault in one action must not leave a window that answers nothing.
            let res = if op == "closed" {
                None
            } else {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    veyr_core::dispatch(&mut state, v, 0)
                }))
                .unwrap_or_else(|_| {
                    restart = began.elapsed() > Duration::from_secs(20);
                    Some(serde_json::json!({"event":"error","message":"Veyr hit an internal error"}))
                })
            };
            if op != "poll" {
                let failed = res.as_ref().filter(|r| r["event"] == "error");
                journal.note(&match failed {
                    Some(r) => format!("{op} failed: {}", r["message"]),
                    None => op.clone(),
                });
            }
            if let Some(r) = res.as_ref() {
                if op == "play" && r["game"] == true && r["settings"]["minimize"] != false {
                    minimize = Some(Instant::now());
                }
                if r["event"] == "exit" {
                    journal.note(&format!("game closed, code {}", r["code"]));
                }
                if session_test && r["releaseUI"] == true {
                    release = true;
                    fs::write("test-release.json", r.to_string())?;
                }
            }
            let _ = reply.send(res.unwrap_or(Value::Null));
            last = Instant::now()
        }
        if release {
            close_windows();
            break;
        }
        if minimize.is_some_and(|at| at.elapsed() > Duration::from_millis(600)) {
            minimize = None;
            show(windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE);
            journal.note("minimized for the game");
        }
        if !test && (looked.elapsed() > Duration::from_secs(1) || named.is_empty()) {
            looked = Instant::now();
            for w in windows_open() {
                // The browser may write its own name while it opens, so ours goes in twice.
                if due(&mut named, w.0 as isize) {
                    let done = identity::name(w, &exe);
                    icon.put(w);
                    journal.note(if done { "taskbar name set" } else { "taskbar name refused" });
                }
            }
            for w in state.game_pid().map(windows_of).unwrap_or_default() {
                if due(&mut named, w.0 as isize) {
                    icon.put(w);
                }
            }
            let now = state.playing();
            if playing && !now {
                minimize = None;
                show(windows::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE);
                journal.note("game ended, window shown again");
            }
            playing = now;
            // The browser can hand the window to a process of its own that was already
            // running, so only the window itself tells whether Veyr is still open.
            if started && last.elapsed() > Duration::from_secs(3) && windows_open().is_empty() {
                journal.note("window closed");
                break;
            }
            // An update replaced Veyr.exe. Switch to it once nothing is running.
            if !restart && stamp(&exe).is_some_and(|at| Some(at) != built)
                && stamp(&exe).and_then(|at| at.elapsed().ok()).is_none_or(|age| age > Duration::from_secs(2))
                && fs::File::open(&exe).is_ok()
            {
                restart = true;
            }
            if restart && !playing && !state.busy() {
                journal.note("restarting");
                close_windows();
                drop(guard);
                Command::new(&exe).arg("--restarted").spawn()?;
                return Ok(());
            }
        }
        if !test && !started && !again && last.elapsed() > Duration::from_secs(8) && windows_open().is_empty() {
            again = true;
            journal.note("no window yet, opening it again");
            let _ = cmd.spawn();
        }
        if !started && last.elapsed() > Duration::from_secs(30) {
            return Err(
                "The browser did not open Veyr. Check your default browser and folder permissions."
                    .into(),
            );
        }
        if test && deadline.elapsed() > Duration::from_secs(if session_test { 55 } else { 45 }) {
            return Err("Smoke timed out".into());
        }
    }
    if session_test && !release {
        return Err("No game frame".into());
    }
    if test && !verified {
        return Err("No response from the launcher".into());
    }
    Ok(())
}
fn main() {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetDefaultDllDirectories(flags: u32) -> i32;
    }
    // Keep mod DLLs out of the launcher without restricting the game process.
    unsafe {
        SetDefaultDllDirectories(0x800);
    }

    let test = env::args().any(|s| s == "--smoke");
    if let Err(e) = run(test) {
        if test {
            let _ = fs::write("smoke-error.txt", e.to_string());
        } else {
            unsafe {
                let _ = MessageBoxW(
                    None,
                    &HSTRING::from(e.to_string()),
                    w!("Veyr"),
                    MB_ICONERROR,
                );
            }
        }
        std::process::exit(1)
    }
}
