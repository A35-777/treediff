use std::path::Path;
use tree_sitter::Language;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LanguageId {
    Rust,
    Python,
    JavaScript,
    TypeScript,
    Tsx,
    Go,
    C,
    Cpp,
    Java,
    Json,
    Toml,
    Yaml,
    Html,
    Css,
    Bash,
    Ruby,
    Zig,
    PlainStructural,
}

impl LanguageId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Python => "python",
            Self::JavaScript => "javascript",
            Self::TypeScript => "typescript",
            Self::Tsx => "tsx",
            Self::Go => "go",
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Java => "java",
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Yaml => "yaml",
            Self::Html => "html",
            Self::Css => "css",
            Self::Bash => "bash",
            Self::Ruby => "ruby",
            Self::Zig => "zig",
            Self::PlainStructural => "structural-fallback",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "rs" | "rust" => Some(Self::Rust),
            "py" | "pyi" | "python" => Some(Self::Python),
            "js" | "mjs" | "cjs" | "jsx" | "javascript" => Some(Self::JavaScript),
            "ts" | "mts" | "cts" | "typescript" => Some(Self::TypeScript),
            "tsx" => Some(Self::Tsx),
            "go" | "golang" => Some(Self::Go),
            "c" => Some(Self::C),
            "cc" | "cpp" | "cxx" | "hpp" | "hxx" | "hh" | "c++" => Some(Self::Cpp),
            "java" => Some(Self::Java),
            "json" | "jsonc" | "jsonl" => Some(Self::Json),
            "toml" => Some(Self::Toml),
            "yaml" | "yml" => Some(Self::Yaml),
            "html" | "htm" => Some(Self::Html),
            "css" | "scss" => Some(Self::Css),
            "sh" | "bash" | "zsh" | "shell" => Some(Self::Bash),
            "rb" | "ruby" | "rake" => Some(Self::Ruby),
            "zig" => Some(Self::Zig),
            "fallback" | "plain" | "text" | "structural-fallback" => Some(Self::PlainStructural),
            _ => None,
        }
    }

    pub fn detect(path: Option<&Path>, source: &str) -> Self {
        if let Some(p) = path {
            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                // Header files `.h`: classify as C++ if C++ keywords appear, else C
                if ext.eq_ignore_ascii_case("h") {
                    if source.contains("class ")
                        || source.contains("namespace ")
                        || source.contains("template<")
                        || source.contains("template <")
                    {
                        return Self::Cpp;
                    }
                    return Self::C;
                }
                if let Some(lang) = Self::from_name(ext) {
                    return lang;
                }
            }
            if let Some(fname) = p.file_name().and_then(|f| f.to_str()) {
                let lower = fname.to_ascii_lowercase();
                if lower == "gemfile" || lower == "rakefile" {
                    return Self::Ruby;
                }
                if lower == "cargo.lock" {
                    return Self::Toml;
                }
                if lower.starts_with(".bash") || lower == ".zshrc" || lower == ".profile" {
                    return Self::Bash;
                }
            }
        }
        // Shebang heuristic
        if let Some(first_line) = source.lines().next()
            && first_line.starts_with("#!")
        {
            if first_line.contains("python") {
                return Self::Python;
            }
            if first_line.contains("node") || first_line.contains("deno") {
                return Self::JavaScript;
            }
            if first_line.contains("bash") || first_line.contains("/sh") {
                return Self::Bash;
            }
            if first_line.contains("ruby") {
                return Self::Ruby;
            }
        }
        Self::PlainStructural
    }

    pub fn ts_language(self) -> Option<Language> {
        Some(match self {
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::Python => tree_sitter_python::LANGUAGE.into(),
            Self::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Self::Go => tree_sitter_go::LANGUAGE.into(),
            Self::C => tree_sitter_c::LANGUAGE.into(),
            Self::Cpp => tree_sitter_cpp::LANGUAGE.into(),
            Self::Java => tree_sitter_java::LANGUAGE.into(),
            Self::Json => tree_sitter_json::LANGUAGE.into(),
            Self::Toml => tree_sitter_toml_ng::LANGUAGE.into(),
            Self::Yaml => tree_sitter_yaml::LANGUAGE.into(),
            Self::Html => tree_sitter_html::LANGUAGE.into(),
            Self::Css => tree_sitter_css::LANGUAGE.into(),
            Self::Bash => tree_sitter_bash::LANGUAGE.into(),
            Self::Ruby => tree_sitter_ruby::LANGUAGE.into(),
            Self::Zig => tree_sitter_zig::LANGUAGE.into(),
            Self::PlainStructural => return None,
        })
    }

    pub fn supported_languages() -> &'static [LanguageId] {
        &[
            Self::Rust,
            Self::Python,
            Self::JavaScript,
            Self::TypeScript,
            Self::Tsx,
            Self::Go,
            Self::C,
            Self::Cpp,
            Self::Java,
            Self::Json,
            Self::Toml,
            Self::Yaml,
            Self::Html,
            Self::Css,
            Self::Bash,
            Self::Ruby,
            Self::Zig,
            Self::PlainStructural,
        ]
    }
}
