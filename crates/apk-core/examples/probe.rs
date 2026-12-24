use apk_core::inspect;

fn main() {
    let path = std::env::args().nth(1).expect("usage: probe <apk>");
    match inspect(&path) {
        Ok(info) => {
            println!("appName: {}", info.app_name);
            println!("package: {}", info.package_name);
            println!("versionName: {} ({})", info.version_name, info.version_code);
            println!("sdk: min {} target {} compile {:?}", info.min_sdk, info.target_sdk, info.compile_sdk);
            println!("launchable: {:?}", info.launchable_activity);
            println!("abis: {:?}", info.abis);
            println!("permissions({}): {:?}", info.permissions.len(), info.permissions);
            println!("features({}): {:?}", info.features.len(), info.features);
            println!("icon bytes(b64): {:?}", info.icon_data_url.as_ref().map(|s| s.len()));
            println!("icon prefix: {:?}", info.icon_data_url.as_ref().map(|s| &s[..s.len().min(40)]));
            println!("size: {} base_size {} split_name {:?} bundle {} splits {:?}", info.package_size, info.base_size, info.split_name, info.is_bundle, info.splits);
            println!("warnings: {:?}", info.warnings);
            match &info.xposed {
                Some(x) => println!(
                    "xposed: kind={} declared={} has_init_asset={} min_version={:?} description={:?} scope={:?} init_entries={:?}",
                    x.kind, x.declared, x.has_init_asset, x.min_version, x.description, x.scope, x.init_entries
                ),
                None => println!("xposed: none"),
            }
        }
        Err(e) => {
            eprintln!("ERROR: {e}");
            std::process::exit(1);
        }
    }
}
