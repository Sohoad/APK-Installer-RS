// Dev-only fake adb.exe used to exercise the install pipeline end-to-end
// without touching a real phone. Not shipped in release builds.
//
// Mirrors the real pipeline: `adb push` copies the APK into a fake device-side
// staging dir while `stat -c %s <remote>` reports growing size (real progress),
// then `pm install-write -S size session name remote_path` and `install-commit`.
//
// Optional env vars:
//   FAKE_ADB_INSTALLED_VC=2000050  report the package as installed with this versionCode
//   FAKE_ADB_INSTALLED_VN=2.0.1    versionName paired with FAKE_ADB_INSTALLED_VC
//   FAKE_ADB_NO_SESSION=1          pm install-create fails -> exercises the adb install fallback
//   FAKE_ADB_WRITE_DELAY_MS=8      per-chunk delay while "pushing" (lets progress be observed)
//   FAKE_ADB_ARGV_LOG=<path>       append every argv line (tests verify `-d` on downgrade)
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

fn stage_dir() -> PathBuf {
    let d = std::env::temp_dir().join("fake_adb_stage");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn staged(remote: &str) -> PathBuf {
    let name = Path::new(remote)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    stage_dir().join(name)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |s: &str| args.iter().any(|a| a == s);
    let joined = args.join(" ");
    if let Ok(path) = std::env::var("FAKE_ADB_ARGV_LOG") {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{joined}");
        }
    }

    if args.first().map(|s| s.as_str()) == Some("version") {
        println!("Android Debug Bridge version 1.0.41");
        println!("Version fake-1.0.0");
        return;
    }
    if has("start-server") || has("kill-server") {
        return;
    }
    if joined.starts_with("devices") {
        println!("List of devices attached");
        println!("fake-5554              device product:fake model:Fake_Phone device:fake transport_id:1");
        return;
    }
    if joined.starts_with("mdns services") {
        println!("List of discovered mdns services");
        return;
    }
    if joined.starts_with("connect") {
        println!("cannot connect to {}: fake adb offline", args.get(1).cloned().unwrap_or_default());
        std::process::exit(1);
    }
    if joined.starts_with("disconnect") {
        println!("disconnected {}", args.get(1).cloned().unwrap_or_default());
        return;
    }
    if joined.starts_with("pair") {
        println!("Successfully paired to fake");
        return;
    }
    // `adb [-s serial] push <local> <remote>`
    if let Some(pos) = args.iter().position(|a| a == "push") {
        let local = args.get(pos + 1).cloned().unwrap_or_default();
        let remote = args.get(pos + 2).cloned().unwrap_or_default();
        let delay: u64 = std::env::var("FAKE_ADB_WRITE_DELAY_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
        let data = match std::fs::read(&local) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("adb: error: cannot stat '{local}': {e}");
                std::process::exit(1);
            }
        };
        let target = staged(&remote);
        let mut f = match std::fs::File::create(&target) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("adb: error: failed to copy '{local}' to '{remote}': {e}");
                std::process::exit(1);
            }
        };
        // Write in chunks so the parent's `stat -c %s` polling sees real growth.
        for chunk in data.chunks(32 * 1024) {
            if f.write_all(chunk).is_err() {
                std::process::exit(1);
            }
            let _ = f.flush();
            sleep(Duration::from_millis(delay));
        }
        println!("{local}: 1 file pushed, 0 skipped. 100.0 MB/s ({} bytes in 0.1s)", data.len());
        return;
    }
    if has("-s") {
        if joined.contains("getprop ro.product.model") {
            println!("Fake_Phone");
            println!("FakeCorp");
            println!("15");
            println!("35");
            println!("fake");
            return;
        }
        if joined.contains("stat -c %s") {
            if let Some(remote) = args.last() {
                match std::fs::metadata(staged(remote)) {
                    Ok(m) => {
                        println!("{}", m.len());
                        return;
                    }
                    Err(_) => {
                        println!("stat: cannot stat '{remote}': No such file or directory");
                        std::process::exit(1);
                    }
                }
            }
            return;
        }
        if joined.contains("mkdir -p") {
            return;
        }
        if joined.contains("rm -rf") {
            if let Ok(rd) = std::fs::read_dir(stage_dir()) {
                for e in rd.flatten() {
                    let _ = std::fs::remove_file(e.path());
                }
            }
            return;
        }
        if joined.contains("dumpsys package") {
            match std::env::var("FAKE_ADB_INSTALLED_VC").ok().and_then(|v| v.trim().parse::<u64>().ok()) {
                Some(vc) => {
                    let vn = std::env::var("FAKE_ADB_INSTALLED_VN").unwrap_or_else(|_| "9.9.9".into());
                    println!("Packages:");
                    println!("  Package [org.fdroid.fdroid] (a1b2c3):");
                    println!("    versionCode={vc} minSdk=24 targetSdk=37");
                    println!("    versionName={vn}");
                }
                None => println!("Unable to find package: fake"),
            }
            return;
        }
        if joined.contains("install-create") {
            if std::env::var("FAKE_ADB_NO_SESSION").is_ok() {
                println!("Error: Unknown option: -S");
                std::process::exit(1);
            }
            sleep(Duration::from_millis(150));
            println!("Success: created install session [1001]");
            return;
        }
        if joined.contains("install-write") {
            let size = args
                .windows(2)
                .find(|w| w[0] == "-S")
                .and_then(|w| w[1].parse::<u64>().ok())
                .unwrap_or(0);
            // Real `pm install-write -S size session name remote_path` reads the
            // already-pushed device-side file (no stdin involved).
            let remote = args.last().cloned().unwrap_or_default();
            let actual = std::fs::metadata(staged(&remote)).map(|m| m.len()).unwrap_or(0);
            if actual == 0 {
                println!("Failure [INSTALL_FAILED_INVALID_APK: fake stage missing]");
                std::process::exit(1);
            }
            sleep(Duration::from_millis(80));
            println!("Success: streamed {size} bytes");
            return;
        }
        if joined.contains("install-commit") {
            sleep(Duration::from_millis(500));
            println!("Success");
            return;
        }
        if joined.contains("install-abandon") {
            println!("Success");
            return;
        }
        if joined.contains("am start") {
            println!("Starting: Intent {{ cmp=fake }}");
            println!("Status: ok");
            return;
        }
        if joined.contains("install-multiple") || joined.contains(" install ") {
            println!("Performing Streamed Install");
            println!("[ 42%] /data/local/tmp/app.apk");
            let _ = std::io::stdout().flush();
            sleep(Duration::from_millis(450));
            println!("[100%] /data/local/tmp/app.apk");
            println!("Success");
            return;
        }
    }
    println!("success");
}
