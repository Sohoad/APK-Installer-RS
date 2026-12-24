// Dev-only fake adb.exe used to exercise the install pipeline end-to-end
// without touching a real phone. Not shipped in release builds.
use std::io::Write;
use std::thread::sleep;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |s: &str| args.iter().any(|a| a == s);
    let joined = args.join(" ");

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
            println!("Unable to find package: fake");
            return;
        }
        if joined.contains("am start") {
            println!("Starting: Intent {{ cmp=fake }}");
            println!("Status: ok");
            return;
        }
        if joined.contains("install") {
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
