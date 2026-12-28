// Git emits slash-separated paths even on Windows. Match whole directory
// components so that e.g. build.rs and src/vendor_api.rs are still counted.
pub(super) fn excluded(path: &str) -> bool {
    let mut parts = path.rsplit('/');
    let file = parts.next().unwrap_or_default();
    parts.any(generated_directory) || generated_file(file)
}

fn generated_directory(dir: &str) -> bool {
    matches!(
        dir,
        "node_modules"
            | "vendor"
            | "Pods"
            | "Carthage"
            | ".venv"
            | "venv"
            | ".yarn"
            | ".gradle"
            | "__pycache__"
            | "target"
            | "dist"
            | "build"
            | ".build"
            | ".next"
            | ".nuxt"
            | ".output"
            | "out"
            | "coverage"
    )
}

fn generated_file(file: &str) -> bool {
    const SUFFIXES: [&str; 5] = [".lock", ".min.js", ".min.css", ".js.map", ".css.map"];
    if SUFFIXES.into_iter().any(|suffix| file.ends_with(suffix)) {
        return true;
    }

    matches!(
        file,
        "package-lock.json"
            | "npm-shrinkwrap.json"
            | "pnpm-lock.yaml"
            | "bun.lockb"
            | "go.sum"
            | "go.work.sum"
            | "Package.resolved"
            | "packages.lock.json"
            | "gradle.lockfile"
    )
}

pub fn language(path: &str) -> &'static str {
    let basename = path.rsplit('/').next().unwrap_or_default();
    let file = basename.to_ascii_lowercase();

    match file.as_str() {
        "dockerfile" | "containerfile" => "Dockerfile",
        "makefile" | "gnumakefile" => "Makefile",
        "cmakelists.txt" => "CMake",
        "gemfile" | "rakefile" | "brewfile" | "podfile" => "Ruby",
        ".bashrc" | ".zshrc" | ".profile" => "Shell",
        name if name.starts_with("dockerfile.") => "Dockerfile",
        _ => {
            let extension = file.rsplit_once('.').map_or("", |(_, extension)| extension);
            language_by_extension(extension)
        }
    }
}

fn language_by_extension(extension: &str) -> &'static str {
    match extension {
        "rs" => "Rust",
        "go" => "Go",
        "swift" => "Swift",
        "kt" | "kts" => "Kotlin",
        "java" => "Java",
        "scala" | "sc" => "Scala",
        "groovy" | "gradle" => "Groovy",
        "c" | "h" => "C",
        "cpp" | "cxx" | "cc" | "hpp" | "hxx" | "hh" => "C++",
        "m" => "Objective-C",
        "mm" => "Objective-C++",
        "cs" | "csx" => "C#",
        "fs" | "fsx" => "F#",
        "py" | "pyi" | "pyw" => "Python",
        "rb" | "gemspec" => "Ruby",
        "php" | "phtml" => "PHP",
        "lua" => "Lua",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "ts" | "tsx" | "mts" | "cts" => "TypeScript",
        "vue" => "Vue",
        "svelte" => "Svelte",
        "astro" => "Astro",
        "dart" => "Dart",
        "html" | "htm" => "HTML",
        "css" => "CSS",
        "scss" | "sass" => "Sass",
        "less" => "Less",
        "sql" => "SQL",
        "graphql" | "gql" => "GraphQL",
        "sh" | "bash" | "zsh" | "fish" => "Shell",
        "ps1" | "psm1" => "PowerShell",
        "bat" | "cmd" => "Batch",
        "dockerfile" => "Dockerfile",
        "mk" => "Makefile",
        "cmake" => "CMake",
        "tf" | "hcl" => "HCL",
        "json" | "jsonc" | "json5" => "JSON",
        "yml" | "yaml" => "YAML",
        "toml" => "TOML",
        "xml" | "plist" => "XML",
        "md" | "mdx" | "markdown" => "Markdown",
        "txt" => "Text",
        _ => "Other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusions_are_scoped_to_components_and_lockfiles() {
        for path in [
            "x/vendor/a",
            "target/debug/tool",
            "Cargo.lock",
            "app/pnpm-lock.yaml",
            "go.sum",
        ] {
            assert!(excluded(path), "{path}");
        }

        for path in [
            "build.rs",
            "src/vendor_api.rs",
            "src/targeting/go.sum.go",
            "lock.ts",
        ] {
            assert!(!excluded(path), "{path}");
        }
    }

    #[test]
    fn special_names_take_precedence_over_extensions() {
        assert_eq!(language("a/CMakeLists.txt"), "CMake");
        assert_eq!(language("a/Dockerfile.dev"), "Dockerfile");
        assert_eq!(language("x/app.test.TSX"), "TypeScript");
        assert_eq!(language("dir.py/file"), "Other");
    }
}
