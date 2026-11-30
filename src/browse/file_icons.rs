//! File tree icons by file extension: SVG files of Material Icon Theme in `assets/icons`.

use std::collections::HashMap;
use std::sync::OnceLock;

use gpui_kit::SharedString;

use crate::app::assets::RAD_ICONS;

/// The icon of a file, by its extension (for `a.compose.yaml`, `compose.yaml` before `yaml`).
/// `None` when no icon has the extension. A light theme gets the icon's light variant, where
/// there is one.
pub fn file_icon(file_name: &str, dark: bool) -> Option<SharedString> {
    let name = file_name.to_lowercase();
    // A leading dot starts a hidden file's name, not an extension.
    let name = name.strip_prefix('.').unwrap_or(&name);
    let icon = name
        .match_indices('.')
        .find_map(|(i, _)| icon_of_extension(&name[i + 1..]))?;
    let variant = if !dark && LIGHT_ICONS.contains(&icon) {
        "_light"
    } else {
        ""
    };
    Some(format!("{RAD_ICONS}{icon}{variant}.svg").into())
}

fn icon_of_extension(ext: &str) -> Option<&'static str> {
    static MAP: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        FILE_ICONS
            .iter()
            .flat_map(|(icon, exts)| exts.iter().map(move |ext| (*ext, *icon)))
            .collect()
    });
    map.get(ext).copied()
}

/// Icons that also have a `<icon>_light.svg` for light themes.
const LIGHT_ICONS: &[&str] = &["toml"];

/// Icon and its file extensions, from Material Icon Theme 5.40.0 (`src/core/icons/fileIcons.ts`):
/// the theme's own extensions for each icon RAD ships (a later theme entry wins an extension;
/// icon-pack entries are left out; extensions in lower case). To add an icon, copy its SVG to `assets/icons` and add a row.
#[rustfmt::skip]
const FILE_ICONS: &[(&str, &[&str])] = &[
    ("assembly", &[
        "a51", "aea", "agc", "ags", "argus", "asm", "binsource", "inc", "mitigus", "ms", "nasm", "s"
    ]),
    ("audio", &[
        "8svx", "aa", "aac", "aax", "ac3", "aif", "aiff", "alac", "amr", "ape", "caf", "cda", "cdr",
        "dss", "ec3", "efs", "enc", "flac", "flp", "gsm", "it", "m3u", "m3u8", "m4a", "m4b", "m4p",
        "m4r", "mid", "mka", "mmf", "mod", "mp3", "mpc", "mscz", "mtm", "mui", "musx", "mxl", "nsa",
        "opus", "pkf", "qcp", "ra", "rf64", "rip", "sdt", "sesx", "sf2", "stap", "tg", "voc", "vqf",
        "wav", "weba", "wfp", "wma", "wpl", "wproj", "wv"
    ]),
    ("c", &["c", "i", "mi"]),
    ("certificate", &["cer", "cert", "crt"]),
    ("clojure", &["clj", "cljc", "cljs", "cljx", "clojure", "edn"]),
    ("cmake", &["cmake"]),
    ("console", &[
        "awk", "bash", "bash_aliases", "bash_login", "bash_logout", "bash_profile", "bashrc", "bat",
        "cmd", "csh", "cshrc", "ebuild", "eclass", "exp", "fish", "ksh", "nu", "profile", "sh",
        "tcsh", "tcshrc", "xprofile", "xsession", "xsessionrc", "xsh", "yash_profile", "yashrc",
        "zlogin", "zlogout", "zprofile", "zsh", "zsh-theme", "zshenv", "zshrc"
    ]),
    ("cpp", &[
        "c++", "c++m", "cc", "ccm", "cp", "cpp", "cppm", "cxx", "cxxm", "h.in", "hpp.in", "ii",
        "ipp", "ixx", "mii", "tpp", "txx"
    ]),
    ("csharp", &["cs", "csharp", "csx"]),
    ("css", &["css"]),
    ("dart", &["dart"]),
    ("database", &[
        "accdb", "accde", "adp", "bak", "bdb", "db", "db3", "dbf", "dblite", "dblite3",
        "debugsymbols", "dsql", "fdb", "feather", "frm", "gdb", "ibd", "kdbx", "ldf", "mdb", "mde",
        "mdf", "myd", "myi", "ndf", "odb", "orc", "parquet", "pdb", "pgsql", "pkb", "pks",
        "plpgsql", "postgres", "psql", "sdf", "sql", "sqlite", "sqlite3"
    ]),
    ("diff", &["diff", "rej"]),
    ("docker", &[
        "compose.yaml", "compose.yml", "containerfile", "containerignore", "docker-compose.yaml",
        "docker-compose.yml", "dockerfile", "dockerignore"
    ]),
    ("document", &["txt"]),
    ("elixir", &["eex", "ex", "exs", "heex", "leex"]),
    ("erlang", &["erl"]),
    ("font", &[
        "bmap", "eot", "fnt", "font", "fonts", "mrf", "ntf", "odttf", "otf", "sui", "suit", "ttc",
        "ttf", "woff", "woff2"
    ]),
    ("fsharp", &["fs", "fsi", "fsproj", "fsscript", "fsx"]),
    ("git", &["patch"]),
    ("go", &["go"]),
    ("gradle", &["gradle"]),
    ("graphql", &["gql", "graphql"]),
    ("groovy", &["groovy", "gvy"]),
    ("h", &["h"]),
    ("haskell", &["hs", "lhs"]),
    ("hpp", &["h++", "hh", "hp", "hpp", "hxx", "inl", "tcc"]),
    ("html", &[
        "asp", "aspx", "htm", "html", "html_vm", "jshtm", "rhtml", "shtml", "volt", "xht", "xhtml"
    ]),
    ("image", &[
        "3fr", "afphoto", "ami", "apx", "ari", "arw", "ase", "aseprite", "avif", "bay", "bmp",
        "bpg", "braw", "brk", "cap", "clip", "cpt", "cr2", "cr3", "crw", "cur", "data", "dcr",
        "dcs", "dds", "dng", "drf", "eip", "eps", "erf", "exr", "fff", "fpx", "gbr", "gif", "gpr",
        "heic", "heif", "icns", "ico", "iiq", "img", "jb2", "jbig2", "jfif", "jng", "jpeg", "jpg",
        "jxl", "jxr", "k25", "kdc", "kra", "ktx", "ktx2", "mdc", "mdp", "mef", "mos", "mrw", "nef",
        "nrw", "obm", "ora", "orf", "pbm", "pdn", "pef", "pgf", "pgm", "pic", "png", "pnm", "ppm",
        "ptx", "pxn", "r3d", "raf", "raw", "reb", "rw2", "rwl", "rwz", "sai", "sr2", "srf", "srw",
        "tga", "tif", "tiff", "webp", "x3f", "xcf"
    ]),
    ("jar", &["jar"]),
    ("java", &["jav", "java", "jsp"]),
    ("javaclass", &["class"]),
    ("javascript", &["cjs", "es6", "esx", "js", "mjs", "pac"]),
    ("json", &[
        "geojson", "har", "json", "json5", "jsonc", "jsonl", "jsonld", "ndjson", "ts.map",
        "tsbuildinfo", "webmanifest"
    ]),
    ("julia", &["jl"]),
    ("jupyter", &["ipynb"]),
    ("key", &[
        "asc", "gpg", "key", "passwd", "pem", "pub", "secret", "sha256", "sha256sum", "sha256sums",
        "shasum"
    ]),
    ("kotlin", &["kt", "kts"]),
    ("less", &["less"]),
    ("lisp", &["cl", "fast", "lisp", "lsp"]),
    ("lock", &["lock"]),
    ("log", &["log"]),
    ("lua", &["lua"]),
    ("makefile", &["mk"]),
    ("markdown", &[
        "copilotmd", "litcoffee", "markdn", "markdown", "md", "mdown", "mdtext", "mdtxt", "mdwn",
        "mkd", "mkdn", "ronn", "rst", "workbook"
    ]),
    ("mdx", &["mdx"]),
    ("nix", &["nix"]),
    ("objective-c", &["m"]),
    ("objective-cpp", &["mm"]),
    ("ocaml", &["cmx", "ml", "mli"]),
    ("pdf", &["pdf"]),
    ("php", &["ctp", "php", "php4", "php5", "phtml"]),
    ("powershell", &["ps1", "ps1xml", "psc1", "psd1", "psm1", "psrc", "pssc"]),
    ("proto", &["proto"]),
    ("python", &["cpy", "gyp", "gypi", "ipy", "py", "pyi", "pyt", "pyw", "rpy"]),
    ("r", &["r", "rhistory", "rmd", "rprofile", "rt"]),
    ("react", &["jsx"]),
    ("react_ts", &["tsx"]),
    ("ruby", &["erb", "gemspec", "podspec", "rake", "rb", "rbi", "rbs", "rbx", "rjs", "ru"]),
    ("rust", &["ron", "rs"]),
    ("sass", &["sass", "scss"]),
    ("scala", &["sc", "scala"]),
    ("settings", &[
        "cfg", "cnf", "conf", "config", "directory", "dlc", "ini", "mak", "npmrc", "option",
        "prefs", "prop", "properties", "props", "repo", "settings", "sln.dotsettings",
        "sln.dotsettings.user", "tool-versions"
    ]),
    ("svelte", &["svelte"]),
    ("svg", &["svg"]),
    ("swift", &[
        "swift", "swiftdeps", "swiftdoc", "swiftmodule", "swiftsourceinfo", "xcplayground"
    ]),
    ("table", &["csv", "ods", "psv", "tsv", "xls", "xlsm", "xlsx"]),
    ("terraform", &["terraformignore", "tf", "tf.json", "tfbackend", "tfstate", "tfvars"]),
    ("tex", &["aux", "clo", "cls", "latex", "ltx", "synctex", "synctex.gz", "tex", "tikz"]),
    ("toml", &["toml", "tosd"]),
    ("tune", &["env"]),
    ("typescript", &["cts", "mts", "ts"]),
    ("video", &[
        "avi", "flv", "gifv", "m2v", "m4v", "mkv", "mov", "mp2", "mp4", "mpe", "mpeg", "mpg", "mpv",
        "ogg", "ogv", "qt", "rm", "rmvb", "vob", "webm", "wmv", "yuv"
    ]),
    ("vim", &["exrc", "gvimrc", "vim", "viminfo", "vimrc"]),
    ("vue", &["vue"]),
    ("webassembly", &["wasm", "wat"]),
    ("xml", &[
        "ascx", "atom", "axaml", "axml", "bpmn", "csl", "csproj.user", "dita", "ditamap", "dmn",
        "dtd", "dtml", "ent", "fxml", "iml", "isml", "jmx", "jrxml", "launch", "manifest", "menu",
        "opml", "owl", "plist", "proj", "project", "publishsettings", "pubxml", "pubxml.user",
        "rdf", "resx", "rng", "rss", "shproj", "storyboard", "targets", "tld", "tmlanguage", "tmx",
        "vbproj", "vbproj.user", "wsdl", "wxi", "wxl", "wxs", "xbl", "xib", "xliff", "xml",
        "xml.dist", "xml.dist.sample", "xmp", "xoml", "xpdl", "xquery", "xsd", "xsl", "xslt", "xul"
    ]),
    ("yaml", &[
        "cff", "eyaml", "eyml", "winget", "yaml", "yaml-tmlanguage", "yaml-tmpreferences",
        "yaml-tmtheme", "yaml.dist", "yml", "yml.dist"
    ]),
    ("zig", &["zig", "zon"]),
    ("zip", &[
        "001", "7z", "apfs", "arj", "br", "brotli", "bz2", "bzip2", "cab", "cpio", "deb", "esd",
        "far", "fat", "gz", "gzip", "hfs", "lha", "liz", "lz", "lz4", "lz5", "lzh", "lzma", "lzma2",
        "ntfs", "rar", "rpm", "squashfs", "swm", "tar", "taz", "tbz", "tbz2", "tgz", "tlz", "tpz",
        "txz", "tz", "tzst", "tzstd", "wim", "xar", "xz", "z", "zip", "zst", "zstd"
    ]),
];

#[cfg(test)]
mod tests {
    use super::{FILE_ICONS, LIGHT_ICONS, file_icon};
    use crate::app::assets::RadIcons;
    use std::collections::HashSet;

    fn icon(name: &str) -> Option<String> {
        file_icon(name, true).map(|p| p.to_string())
    }

    #[test]
    fn files_get_the_icon_of_their_extension() {
        assert_eq!(icon("README.md").as_deref(), Some("rad/icons/markdown.svg"));
        assert_eq!(icon("NOTES.MD").as_deref(), Some("rad/icons/markdown.svg"));
        assert_eq!(icon("main.rs").as_deref(), Some("rad/icons/rust.svg"));
        assert_eq!(icon("Greeter.java").as_deref(), Some("rad/icons/java.svg"));
        assert_eq!(
            icon("build.gradle.kts").as_deref(),
            Some("rad/icons/kotlin.svg")
        );
        // The longest known extension wins.
        assert_eq!(
            icon("app.compose.yaml").as_deref(),
            Some("rad/icons/docker.svg")
        );
        assert_eq!(icon("ci.yaml").as_deref(), Some("rad/icons/yaml.svg"));
        for none in ["md", ".md", "Makefile", "x.unknown-ext", "trailing."] {
            assert_eq!(icon(none), None, "{none}");
        }
    }

    #[test]
    fn a_light_theme_uses_the_light_variant_where_there_is_one() {
        let path = |name, dark| file_icon(name, dark).map(|p| p.to_string());
        assert_eq!(
            path("Cargo.toml", false).as_deref(),
            Some("rad/icons/toml_light.svg")
        );
        assert_eq!(
            path("Cargo.toml", true).as_deref(),
            Some("rad/icons/toml.svg")
        );
        assert_eq!(
            path("main.rs", false).as_deref(),
            Some("rad/icons/rust.svg")
        );
    }

    #[test]
    fn every_icon_in_the_table_is_shipped_and_each_extension_has_one_icon() {
        let mut seen = HashSet::new();
        for (icon, exts) in FILE_ICONS {
            assert!(RadIcons::get(&format!("{icon}.svg")).is_some(), "{icon}");
            for ext in *exts {
                assert!(seen.insert(*ext), "{ext} is listed twice");
                assert_eq!(*ext, ext.to_lowercase());
            }
        }
        for icon in LIGHT_ICONS {
            assert!(
                RadIcons::get(&format!("{icon}_light.svg")).is_some(),
                "{icon}"
            );
        }
    }
}
