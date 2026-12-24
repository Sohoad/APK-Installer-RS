// Dev-only fake adb.exe used to exercise the install pipeline end-to-end
// without touching a real phone. Not shipped in release builds.
//
// Optional env vars:
//   FAKE_ADB_INSTALLED_VC=2000050  report the package as installed with this versionCode
//   FAKE_ADB_INSTALLED_VN=2.0.1    versionName paired with FAKE_ADB_INSTALLED_VC
//   FAKE_ADB_NO_SESSION=1          pm install-create fails -> exercises the adb install fallback
//   FAKE_ADB_WRITE_DELAY_MS=8      per-chunk delay in pm install-write (lets progress be observed)
use std::io::{Read, Write};
use std::thread::sleep;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |s: &str| args.iter().any(|a| a == s);
    let joined = args.join(" ");
    // Optional argv tracing for tests (e.g. verifying `-d` on downgrade).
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
    if has("-s") {
        if joined.contains("getprop ro.product.model") {
            println!("Fake_Phone");
            println!("FakeCorp");
            println!("15");
            println!("35");
            println!("fake");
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
            let delay: u64 = std::env::var("FAKE_ADB_WRITE_DELAY_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
            let mut buf = [0u8; 32 * 1024];
            let mut total: u64 = 0;
            let mut stdin = std::io::stdin();
            loop {
                match stdin.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        total += n as u64;
                        sleep(Duration::from_millis(delay));
                    }
                    Err(_) => break,
                }
            }
            println!("Success: streamed {total} bytes");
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
