//! 图标表和各语言的文字和 Mac 版共用一份，编译时变成只读的表：运行时不用读文件、不用解析，也不占内存。
use std::fmt::Write;
use std::{env, fs, path::Path};

use serde_json::Value;

fn main() {
    let out = env::var("OUT_DIR").unwrap();
    let here = env::var("CARGO_MANIFEST_DIR").unwrap();
    let read = |name: &str| -> Value {
        let file = Path::new(&here).join("../..").join(name);
        println!("cargo::rerun-if-changed={}", file.display());
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap()
    };

    let mut code = String::from("&[\n");
    for b in read("Resources/brands.json").as_array().unwrap() {
        let list = |k: &str| format!("&{:?}", b[k].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap()).collect::<Vec<_>>()).unwrap_or_default());
        let color = u32::from_str_radix(&b["color"].as_str().unwrap()[1..], 16).unwrap();
        writeln!(code, "Brand {{ key: {:?}, title: {:?}, color: {color:#x}, names: {}, path: {:?}, manage: {:?}, mail: {} }},", b["key"].as_str().unwrap(), b["title"].as_str().unwrap(), list("names"), b["path"].as_str(), b["manage"].as_str(), list("mail")).unwrap();
    }
    fs::write(Path::new(&out).join("brands.rs"), code + "]").unwrap();

    for lang in ["zh-Hant", "en-US", "en-GB", "ja"] {
        // 只有 Windows 版才有的话单独放，和共用的那份不能重
        let mut tables = vec![read(&format!("Resources/Languages/{lang}.json"))];
        if lang != "en-GB" { tables.push(read(&format!("windows/Languages/{lang}.json"))); }
        let mut rows: Vec<_> = tables.iter().flat_map(|t| t.as_object().unwrap()).map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned())).collect();
        rows.sort();
        if let Some(w) = rows.windows(2).find(|w| w[0].0 == w[1].0) { panic!("{lang} 里有两份“{}”", w[0].0); }
        let mut code = String::from("&[\n");
        for (k, v) in rows { writeln!(code, "({k:?}, {v:?}),").unwrap(); }
        fs::write(Path::new(&out).join(format!("{lang}.rs")), code + "]").unwrap();
    }
}
