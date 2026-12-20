use std::path::{Path, PathBuf};

fn collect_cxx(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", dir.display()))
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("cxx"))
        .collect();
    files.sort();
    files
}

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir
        .join("..")
        .join("..")
        .join("..")
        .canonicalize()
        .expect("repo root");

    let sci_dir = repo_root.join("scintilla");
    let lex_dir = repo_root.join("lexilla");
    let boost_dir = repo_root.join("boostregex");

    println!("cargo:rerun-if-changed=bridge/notespp_bridge.h");
    println!("cargo:rerun-if-changed=bridge/notespp_bridge.mm");

    // 1. Lexilla (C++20)
    let mut lex_files = vec![lex_dir.join("src").join("Lexilla.cxx")];
    lex_files.extend(collect_cxx(&lex_dir.join("lexlib")));
    lex_files.extend(collect_cxx(&lex_dir.join("lexers")));

    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .include(sci_dir.join("include"))
        .include(lex_dir.join("include"))
        .include(lex_dir.join("lexlib"))
        .include(manifest_dir.join("bridge").join("shim_win"))
        .define("LEXILLA_NO_EXPORT", None)
        .define("NDEBUG", None)
        .warnings(false)
        .files(&lex_files)
        .compile("lexilla");

    // 2. Scintilla core + Notepad++ Boost.Regex (C++20)
    let mut sci_core_files = collect_cxx(&sci_dir.join("src"));
    sci_core_files.push(boost_dir.join("BoostRegExSearch.cxx"));
    sci_core_files.push(boost_dir.join("UTF8DocumentIterator.cxx"));
    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .include(sci_dir.join("include"))
        .include(sci_dir.join("src"))
        .include(&boost_dir)
        .define("SCI_OWNREGEX", None)
        .define("BOOST_REGEX_STANDALONE", None)
        .define("NDEBUG", None)
        .warnings(false)
        .files(&sci_core_files)
        .compile("scintilla_core");

    // 3. Scintilla Cocoa backend + C-ABI bridge (Objective-C++20 with ARC)
    let sci_cocoa_files = [
        sci_dir.join("cocoa").join("InfoBar.mm"),
        sci_dir.join("cocoa").join("PlatCocoa.mm"),
        sci_dir.join("cocoa").join("ScintillaCocoa.mm"),
        sci_dir.join("cocoa").join("ScintillaView.mm"),
        manifest_dir.join("bridge").join("notespp_bridge.mm"),
    ];

    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .flag("-fobjc-arc")
        .include(sci_dir.join("include"))
        .include(sci_dir.join("src"))
        .include(sci_dir.join("cocoa"))
        .include(lex_dir.join("include"))
        .include(manifest_dir.join("bridge"))
        .define("SCI_OWNREGEX", None)
        .define("NDEBUG", None)
        .warnings(false)
        .files(&sci_cocoa_files)
        .compile("scintilla_cocoa_bridge");

    println!("cargo:rustc-link-lib=framework=Cocoa");
    println!("cargo:rustc-link-lib=framework=QuartzCore");
}
