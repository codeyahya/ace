//! Backend-owned extension catalogue, installation records, and ACE-local PATH.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

const NODE_ID: &str = "realitystudios.node";
const NODE_VERSION: &str = "v26.15.1";
const NODE_ARCHIVE: &str = "node-v26.15.1-win-x64.zip";
const NODE_ARCHIVE_ROOT: &str = "node-v26.15.1-win-x64";
const NODE_DOWNLOAD_URL: &str = "https://nodejs.org/dist/v26.15.1/node-v26.15.1-win-x64.zip";
const NODE_SHA256: &str = "d2547f11d5f9b9d227c73ae32ce7c47ea9acfdf1fe77421268909c5e0c37de1e";
const PYTHON_ID: &str = "realitystudios.python";
const PYTHON_VERSION: &str = "3.13.17";
const PYTHON_ARCHIVE: &str = "python-3.13.17-amd64.zip";
const PYTHON_ARCHIVE_URL: &str =
    "https://www.python.org/ftp/python/3.13.17/python-3.13.17-amd64.zip";
const PYTHON_ARCHIVE_SHA256: &str =
    "b26ca4b4ee51e157836049934d2b8eabd55939be296f3130254251b6df96ec2f";
const PYTHON_WHEELS: &[TrustedArtifact] = &[
    TrustedArtifact { filename: "typing_extensions-4.16.0-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/49/d3/b8441a820a491ddfc024b0b0cf0393375b75ea13866d9c66727e54c2fc80/typing_extensions-4.16.0-py3-none-any.whl", sha256: "481caa481374e813c1b176ada14e97f1f67a4539ce9cfeb3f350d78d6370c2e8", requirement: Some("typing-extensions==4.16.0") },
    TrustedArtifact { filename: "packaging-26.3-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/63/34/ba1c580383c9eada3711951fef0795c80b829a078d72188184bcab9dd527/packaging-26.3-py3-none-any.whl", sha256: "d7193f7c8e4e93f444fde0262bf90af30e16fa0ad0ad44cb553c87339b23cd1c", requirement: Some("packaging==26.3") },
    TrustedArtifact { filename: "click-8.5.1-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/31/7d/164b7ffc8624fe9efb4221bf9af485d5c1e41b9ae118045d2b6dc5457d8b/click-8.5.1-py3-none-any.whl", sha256: "8bb5376d2006950386f8c6427613334a2acadc5f559cb80e638d00b4df957e37", requirement: Some("click==8.5.1") },
    TrustedArtifact { filename: "python_lsp_server-1.15.0-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/c2/4a/b4abc04dcc65c985fa66d6486393ad3051ff485ccabd9727aea43a242f88/python_lsp_server-1.15.0-py3-none-any.whl", sha256: "d6ac11b467021310498f2dffb2edf09629bbcfe0d3073156db2337334a60463f", requirement: Some("python-lsp-server==1.15.0") },
    TrustedArtifact { filename: "python_lsp_ruff-2.3.4-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/ab/9e/0f9412498fa72a016226e34dfff0c2c85383bb78133d8c1e55edf3c97106/python_lsp_ruff-2.3.4-py3-none-any.whl", sha256: "d2b60546f52cb19cdb4402f65c2f417e883b21c116a973eb52992d512e345083", requirement: Some("python-lsp-ruff==2.3.4") },
    TrustedArtifact { filename: "ruff-0.17.8-py3-none-win_amd64.whl", url: "https://files.pythonhosted.org/packages/78/5d/dea1523ad4c93242561f12253f1abf8007da8f065670190e1262fc6144a5/ruff-0.17.8-py3-none-win_amd64.whl", sha256: "8113402adfdac5d658656755bc8c56f457d28a9396aa6668c97d14df7f6a46d2", requirement: Some("ruff==0.17.8") },
    TrustedArtifact { filename: "debugpy-1.8.23-cp313-cp313-win_amd64.whl", url: "https://files.pythonhosted.org/packages/fe/9e/ff722619ffa5daa8cbd67ab8f8b84c3c521f981b33159c84e87fe8fa3a8c/debugpy-1.8.23-cp313-cp313-win_amd64.whl", sha256: "b7e256ff61fe1c247434f55d076e4491038351f0f74586715652993a7120f1de", requirement: Some("debugpy==1.8.23") },
    TrustedArtifact { filename: "jedi-0.20.2-py2.py3-none-any.whl", url: "https://files.pythonhosted.org/packages/23/e3/9128c281649c71379718df4f3bf56ab9963a328a51ced875182047fb3e92/jedi-0.20.2-py2.py3-none-any.whl", sha256: "cd9f187fc3e25f7ebe0f512b436369db1f9d8b7c242a0b23159a7c0fd012fb1b", requirement: Some("jedi==0.20.2") },
    TrustedArtifact { filename: "parso-0.8.8-py2.py3-none-any.whl", url: "https://files.pythonhosted.org/packages/3f/fc/0a927d03596f10033d4c46170e06428475e2c805dcd374c1ddb605c561cf/parso-0.8.8-py2.py3-none-any.whl", sha256: "240c5454e1bd2bcde472260640c1bd2ca64ca208f9e774296275fe9ee231b98c", requirement: Some("parso==0.8.8") },
    TrustedArtifact { filename: "python_lsp_jsonrpc-1.1.2-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/cb/d9/656659d5b5d5f402b2b174cd0ba9bc827e07ce3c0bf88da65424baf64af8/python_lsp_jsonrpc-1.1.2-py3-none-any.whl", sha256: "7339c2e9630ae98903fdaea1ace8c47fba0484983794d6aafd0bd8989be2b03c", requirement: Some("python-lsp-jsonrpc==1.1.2") },
    TrustedArtifact { filename: "cattrs-26.2.1-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/e8/cf/22794a399d99480486120e26e879ef008e21f5e85274c2ed591d568bb326/cattrs-26.2.1-py3-none-any.whl", sha256: "a12aaa3453dc8f633a815293179f08b7421ed18d2575c459c3c736f840beac24", requirement: Some("cattrs==26.2.1") },
    TrustedArtifact { filename: "attrs-26.1.0-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/64/b4/17d4b0b2a2dc85a6df63d1157e028ed19f90d4cd97c36717afef2bc2f395/attrs-26.1.0-py3-none-any.whl", sha256: "c647aa4a12dfbad9333ca4e71fe62ddc36f4e63b2d260a37a8b83d2f043ac309", requirement: Some("attrs==26.1.0") },
    TrustedArtifact { filename: "lsprotocol-2025.0.0-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/7b/f0/92f2d609d6642b5f30cb50a885d2bf1483301c69d5786286500d15651ef2/lsprotocol-2025.0.0-py3-none-any.whl", sha256: "f9d78f25221f2a60eaa4a96d3b4ffae011b107537facee61d3da3313880995c7", requirement: Some("lsprotocol==2025.0.0") },
    TrustedArtifact { filename: "pluggy-1.7.0-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/40/9e/2b38731e0fc536806f16490e1a12d7f0dc2a1235aa8cc07bcc75416a7daa/pluggy-1.7.0-py3-none-any.whl", sha256: "7dd7b0d8832ba3cb632c306926ded123429211b83641b35dc5c41ad2d34f9bec", requirement: Some("pluggy==1.7.0") },
    TrustedArtifact { filename: "ujson-6.1.0-cp313-cp313-win_amd64.whl", url: "https://files.pythonhosted.org/packages/45/6a/1aadd4c403bf5753e673a6ad0bdc2c69745c4a28f556db6b01dbae375f7f/ujson-6.1.0-cp313-cp313-win_amd64.whl", sha256: "d06b767b8bdf43cdb45f9a6e76f89b198de304b02c548fdf0580d3b679973532", requirement: Some("ujson==6.1.0") },
    TrustedArtifact { filename: "black-26.12.0-cp313-cp313-win_amd64.whl", url: "https://files.pythonhosted.org/packages/57/bc/ee89a1e5a6bfb64dfbb934bdcdb4936ec05b42efc7abe8acc2c075e88be6/black-26.12.0-cp313-cp313-win_amd64.whl", sha256: "d13f8961b64a900e72f9c330a023c97e2cd0a3d26a95c1b0daeb094557c98afa", requirement: Some("black==26.12.0") },
    TrustedArtifact { filename: "pytokens-0.4.1-cp313-cp313-win_amd64.whl", url: "https://files.pythonhosted.org/packages/a7/c9/c3161313b4ca0c601eeefabd3d3b576edaa9afdefd32da97210700e47652/pytokens-0.4.1-cp313-cp313-win_amd64.whl", sha256: "9bd7d7f544d362576be74f9d5901a22f317efc20046efe2034dced238cbbfe78", requirement: Some("pytokens==0.4.1") },
    TrustedArtifact { filename: "mypy_extensions-1.2.0-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/b5/99/7b1adac7e97ce7bbda34792dc6e9b2f5cc5cffd1875883f78a818b2a2687/mypy_extensions-1.2.0-py3-none-any.whl", sha256: "993e7a20aa5671eb41a7132cf555af30062da99729601601b9a8382b11cae768", requirement: Some("mypy-extensions==1.2.0") },
    TrustedArtifact { filename: "pathspec-1.1.1-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/f1/d9/7fb5aa316bc299258e68c73ba3bddbc499654a07f151cba08f6153988714/pathspec-1.1.1-py3-none-any.whl", sha256: "a00ce642f577bf7f473932318056212bc4f8bfdf53128c78bbd5af0b9b20b189", requirement: Some("pathspec==1.1.1") },
    TrustedArtifact { filename: "platformdirs-4.16.0-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/f3/6a/0fa5bfa0587d7d9285b6d07bfbd1b27bd73cfd934119bd58998e77550c4d/platformdirs-4.16.0-py3-none-any.whl", sha256: "b1e850499b77dd0c1d949a34c72f54efa964c59e66eb94bcc9ea05ceeb33dc18", requirement: Some("platformdirs==4.16.0") },
    TrustedArtifact { filename: "docstring_to_markdown-0.17-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/56/7b/af3d0da15bed3a8665419bb3a630585756920f4ad67abfdfef26240ebcc0/docstring_to_markdown-0.17-py3-none-any.whl", sha256: "fd7d5094aa83943bf5f9e1a13701866b7c452eac19765380dead666e36d3711c", requirement: Some("docstring-to-markdown==0.17") },
    TrustedArtifact { filename: "importlib_metadata-10.2.0-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/7f/61/0c0fae37eb561d8fddb788cbae0f227051628d70d67498a8a116c1f547d7/importlib_metadata-10.2.0-py3-none-any.whl", sha256: "c7a4bf1c7479601f6b8e437cfc14f4f77028ba62a8f34ae95cd93d9774dfba51", requirement: Some("importlib-metadata==10.2.0") },
    TrustedArtifact { filename: "lazy_importer-0.1.0-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/0a/28/7ded071d0975dcc6d5d106ffbf7b3ca420f7caa3b8a235fa604b6e37032a/lazy_importer-0.1.0-py3-none-any.whl", sha256: "bd93fab7bef18e842eea02b839410954d37889140dc64ca4d9680aec6880c739", requirement: Some("lazy-importer==0.1.0") },
    TrustedArtifact { filename: "zipp-4.1.2-py3-none-any.whl", url: "https://files.pythonhosted.org/packages/b8/44/7bd2007260da11cccca29ba2d4c345f1287aa663db38ee7cefeabf6386a5/zipp-4.1.2-py3-none-any.whl", sha256: "b30cb6cd253122169c47de245ca24a86bac2a5d3802ba15bf7ba6414eb9e144d", requirement: Some("zipp==4.1.2") },
];
const MAX_ARCHIVE_BYTES: u64 = 100 * 1024 * 1024;
const MAX_EXTRACTED_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 20_000;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionCatalogueItem {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub publisher_domain: String,
    pub certified_publisher: bool,
    pub version: String,
    pub description: String,
    pub categories: Vec<String>,
    pub keywords: Vec<String>,
    pub supported_platforms: Vec<String>,
    pub supported: bool,
    pub executable_directories: Vec<String>,
    pub executables: Vec<String>,
    pub components: Vec<String>,
    pub installation_type: String,
    pub source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledExtension {
    pub id: String,
    pub version: String,
    pub install_directory: String,
    pub executable_directories: Vec<String>,
    pub executables: Vec<String>,
    #[serde(default)]
    pub tools: Vec<ExtensionToolProvider>,
    pub archive_sha256: String,
    pub installed_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionToolProvider {
    pub id: String,
    pub kind: String,
    pub languages: Vec<String>,
    pub executable: String,
    pub arguments: Vec<String>,
    pub executable_directories: Vec<String>,
    pub environment: BTreeMap<String, String>,
    pub working_directory: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionProgress {
    pub id: String,
    pub phase: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<u8>,
}

#[derive(Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct InstalledDatabase {
    extensions: BTreeMap<String, InstalledExtension>,
}

#[derive(Clone, Copy)]
struct TrustedArtifact {
    filename: &'static str,
    url: &'static str,
    sha256: &'static str,
    requirement: Option<&'static str>,
}

#[derive(Clone, Copy)]
enum InstallRecipe {
    RootedZip { root: &'static str },
    PythonDevelopmentPack,
}

#[derive(Clone, Copy)]
struct TrustedPackage {
    item: ExtensionCatalogueItemStatic,
    artifacts: &'static [TrustedArtifact],
    recipe: InstallRecipe,
    tools: &'static [ExtensionToolProviderStatic],
}

#[derive(Clone, Copy)]
struct ExtensionToolProviderStatic {
    id: &'static str,
    kind: &'static str,
    languages: &'static [&'static str],
    executable: &'static str,
    arguments: &'static [&'static str],
    executable_directories: &'static [&'static str],
    environment: &'static [(&'static str, &'static str)],
    working_directory: Option<&'static str>,
}

const NODE_TOOLS: &[ExtensionToolProviderStatic] = &[
    ExtensionToolProviderStatic {
        id: "node",
        kind: "runtime",
        languages: &[
            "javascript",
            "javascriptreact",
            "typescript",
            "typescriptreact",
        ],
        executable: "node.exe",
        arguments: &[],
        executable_directories: &["."],
        environment: &[],
        working_directory: None,
    },
    ExtensionToolProviderStatic {
        id: "node-typescript-runner",
        kind: "typescript-runner",
        languages: &["typescript", "typescriptreact"],
        executable: "node.exe",
        arguments: &["--experimental-strip-types"],
        executable_directories: &["."],
        environment: &[],
        working_directory: None,
    },
];

const PYTHON_TOOLS: &[ExtensionToolProviderStatic] = &[ExtensionToolProviderStatic {
    id: "python-lsp",
    kind: "language-server",
    languages: &["python"],
    executable: "python.exe",
    arguments: &["-m", "pylsp"],
    executable_directories: &["."],
    environment: &[],
    working_directory: None,
}];

#[derive(Clone, Copy)]
struct ExtensionCatalogueItemStatic {
    id: &'static str,
    name: &'static str,
    publisher: &'static str,
    publisher_domain: &'static str,
    certified_publisher: bool,
    version: &'static str,
    description: &'static str,
    categories: &'static [&'static str],
    keywords: &'static [&'static str],
    supported_platforms: &'static [&'static str],
    executable_directories: &'static [&'static str],
    executables: &'static [&'static str],
    components: &'static [&'static str],
    installation_type: &'static str,
    source: &'static str,
}

const NODE_ARTIFACTS: &[TrustedArtifact] = &[TrustedArtifact {
    filename: NODE_ARCHIVE,
    url: NODE_DOWNLOAD_URL,
    sha256: NODE_SHA256,
    requirement: None,
}];

const PYTHON_ARTIFACTS: &[TrustedArtifact] = &[
    TrustedArtifact {
        filename: PYTHON_ARCHIVE,
        url: PYTHON_ARCHIVE_URL,
        sha256: PYTHON_ARCHIVE_SHA256,
        requirement: None,
    },
    PYTHON_WHEELS[0],
    PYTHON_WHEELS[1],
    PYTHON_WHEELS[2],
    PYTHON_WHEELS[3],
    PYTHON_WHEELS[4],
    PYTHON_WHEELS[5],
    PYTHON_WHEELS[6],
    PYTHON_WHEELS[7],
    PYTHON_WHEELS[8],
    PYTHON_WHEELS[9],
    PYTHON_WHEELS[10],
    PYTHON_WHEELS[11],
    PYTHON_WHEELS[12],
    PYTHON_WHEELS[13],
    PYTHON_WHEELS[14],
    PYTHON_WHEELS[15],
    PYTHON_WHEELS[16],
    PYTHON_WHEELS[17],
    PYTHON_WHEELS[18],
    PYTHON_WHEELS[19],
    PYTHON_WHEELS[20],
    PYTHON_WHEELS[21],
    PYTHON_WHEELS[22],
    PYTHON_WHEELS[23],
];

const TRUSTED_PACKAGES: &[TrustedPackage] = &[TrustedPackage {
    item: ExtensionCatalogueItemStatic {
        id: NODE_ID,
        name: "Node.js Runtime",
        publisher: "Reality Studios",
        publisher_domain: "realitystudios.com",
        certified_publisher: true,
        version: NODE_VERSION,
        description: "Optional JavaScript and TypeScript runtime. ACE keeps your existing system Node.js ahead of this installation.",
        categories: &["Programming Languages", "Runtimes"],
        keywords: &["node", "nodejs", "javascript", "typescript", "npm", "npx"],
        supported_platforms: &["windows-x64"],
        executable_directories: &["."],
        executables: &["node.exe", "npm.cmd", "npx.cmd"],
        components: &["Node.js runtime", "npm", "npx", "native offline TypeScript runner"],
        installation_type: "zip-archive",
        source: "Node.js official distribution",
    },
    artifacts: NODE_ARTIFACTS,
    recipe: InstallRecipe::RootedZip { root: NODE_ARCHIVE_ROOT },
    tools: NODE_TOOLS,
}, TrustedPackage {
    item: ExtensionCatalogueItemStatic {
        id: PYTHON_ID,
        name: "Python",
        publisher: "Reality Studios",
        publisher_domain: "realitystudios.com",
        certified_publisher: true,
        version: PYTHON_VERSION,
        description: "Complete Python development environment for ACE with CPython, pip, pylsp, Ruff, and debugpy.",
        categories: &["Programming Language"],
        keywords: &["python", "cpython", "pip", "pylsp", "language server", "ruff", "lint", "format", "debugpy", "debugger"],
        supported_platforms: &["windows-x64"],
        executable_directories: &[".", "Scripts"],
        executables: &["python.exe", "pythonw.exe", "Scripts/pip.cmd", "Scripts/pylsp.cmd", "Scripts/ruff.exe"],
        components: &["CPython 3.13.17", "pip 26.2.2", "python-lsp-server 1.15.0", "python-lsp-ruff 2.3.4", "Ruff 0.17.8", "debugpy 1.8.23 (library; no ACE debugger UI)"],
        installation_type: "verified-multi-artifact-runtime-and-wheel-lock",
        source: "CPython official Windows distribution and hash-locked PyPI wheels",
    },
    artifacts: PYTHON_ARTIFACTS,
    recipe: InstallRecipe::PythonDevelopmentPack,
    tools: PYTHON_TOOLS,
}];

pub struct ExtensionOperationLock(pub tokio::sync::Mutex<()>);

fn package(id: &str) -> Option<&'static TrustedPackage> {
    TRUSTED_PACKAGES.iter().find(|entry| entry.item.id == id)
}

fn current_platform() -> &'static str {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "windows-x64"
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        "windows-arm64"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "linux-x64"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "macos-arm64"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "macos-x64"
    } else {
        "unsupported"
    }
}

fn public_item(item: &ExtensionCatalogueItemStatic) -> ExtensionCatalogueItem {
    ExtensionCatalogueItem {
        id: item.id.to_string(),
        name: item.name.to_string(),
        publisher: item.publisher.to_string(),
        publisher_domain: item.publisher_domain.to_string(),
        certified_publisher: item.certified_publisher,
        version: item.version.to_string(),
        description: item.description.to_string(),
        categories: item
            .categories
            .iter()
            .map(|value| (*value).to_string())
            .collect(),
        keywords: item
            .keywords
            .iter()
            .map(|value| (*value).to_string())
            .collect(),
        supported_platforms: item
            .supported_platforms
            .iter()
            .map(|value| (*value).to_string())
            .collect(),
        supported: item.supported_platforms.contains(&current_platform()),
        executable_directories: item
            .executable_directories
            .iter()
            .map(|value| (*value).to_string())
            .collect(),
        executables: item
            .executables
            .iter()
            .map(|value| (*value).to_string())
            .collect(),
        components: item
            .components
            .iter()
            .map(|value| (*value).to_string())
            .collect(),
        installation_type: item.installation_type.to_string(),
        source: item.source.to_string(),
    }
}

fn extension_root(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("Could not locate ACE local application data: {error}"))?
        .join("extensions"))
}

pub fn tool_providers_for_language(
    app: &AppHandle,
    language: &str,
    kind: &str,
) -> Result<Vec<(PathBuf, ExtensionToolProvider)>, String> {
    let root = extension_root(app)?;
    let database = read_database(app)?;
    let mut providers = Vec::new();
    for (id, record) in database.extensions {
        let Some(package) = package(&id) else {
            continue;
        };
        if !validate_installation(&root, package, &record) {
            continue;
        }
        let install_dir = PathBuf::from(&record.install_directory);
        let Ok(canonical_root) = install_dir.canonicalize() else {
            continue;
        };
        // Python launch metadata is supplied by the application catalogue so
        // existing installs can adopt the direct interpreter invocation.
        // Preserve the installed provider declarations for every other pack.
        let provider_declarations = if id == PYTHON_ID {
            declared_tools(package)
        } else {
            record.tools.clone()
        };
        for provider in provider_declarations.into_iter().filter(|provider| {
            provider.kind == kind && provider.languages.iter().any(|value| value == language)
        }) {
            let executable_rel = Path::new(&provider.executable);
            if executable_rel.is_absolute()
                || executable_rel
                    .components()
                    .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
            {
                continue;
            }
            let executable = install_dir.join(executable_rel);
            let Ok(canonical_executable) = executable.canonicalize() else {
                continue;
            };
            if !canonical_executable.is_file() || !canonical_executable.starts_with(&canonical_root)
            {
                continue;
            }
            let directories_valid = provider.executable_directories.iter().all(|relative| {
                let path = Path::new(relative);
                !path.is_absolute()
                    && !path
                        .components()
                        .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
                    && install_dir
                        .join(path)
                        .canonicalize()
                        .is_ok_and(|canonical| {
                            canonical.is_dir() && canonical.starts_with(&canonical_root)
                        })
            });
            if directories_valid {
                providers.push((canonical_root.clone(), provider));
            }
        }
    }
    Ok(providers)
}

pub fn extension_tool_directories(app: &AppHandle) -> Result<Vec<PathBuf>, String> {
    let root = extension_root(app)?;
    let database = read_database(app)?;
    let mut result = Vec::new();
    for (id, record) in database.extensions {
        let Some(package) = package(&id) else {
            continue;
        };
        if !validate_installation(&root, package, &record) {
            continue;
        }
        let install_dir = PathBuf::from(record.install_directory);
        let Ok(canonical_root) = install_dir.canonicalize() else {
            continue;
        };
        for relative in record.executable_directories.iter().chain(
            record
                .tools
                .iter()
                .flat_map(|tool| tool.executable_directories.iter()),
        ) {
            let path = Path::new(relative);
            if path.is_absolute()
                || path
                    .components()
                    .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
            {
                continue;
            }
            if let Ok(directory) = install_dir.join(path).canonicalize() {
                if directory.is_dir()
                    && directory.starts_with(&canonical_root)
                    && !result.contains(&directory)
                {
                    result.push(directory);
                }
            }
        }
    }
    Ok(result)
}

pub fn extension_environment(app: &AppHandle) -> Result<BTreeMap<String, String>, String> {
    let root = extension_root(app)?;
    let database = read_database(app)?;
    let mut environment = BTreeMap::new();
    for (id, record) in database.extensions {
        let Some(package) = package(&id) else {
            continue;
        };
        if !validate_installation(&root, package, &record) {
            continue;
        }
        for provider in record.tools {
            for (key, value) in provider.environment {
                if !key.is_empty()
                    && !key.contains('=')
                    && !key.contains('\0')
                    && !value.contains('\0')
                {
                    environment.insert(key, value);
                }
            }
        }
    }
    Ok(environment)
}

fn metadata_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("Could not locate ACE local application data: {error}"))?
        .join("metadata")
        .join("installed.json"))
}

fn download_cache(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("Could not locate ACE local application data: {error}"))?
        .join("cache")
        .join("downloads"))
}

fn read_database(app: &AppHandle) -> Result<InstalledDatabase, String> {
    read_database_at(&metadata_path(app)?)
}

fn read_database_at(path: &Path) -> Result<InstalledDatabase, String> {
    if !path.exists() {
        return Ok(InstalledDatabase::default());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("Could not read installed extension metadata: {error}"))?;
    serde_json::from_str(&text)
        .map_err(|error| format!("Installed extension metadata is invalid: {error}"))
}

fn write_database_at(path: &Path, database: &InstalledDatabase) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or("Could not locate extension metadata directory.")?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create extension metadata directory: {error}"))?;
    let temporary = parent.join(format!("installed.{}.tmp", std::process::id()));
    let serialized = serde_json::to_vec_pretty(database)
        .map_err(|error| format!("Could not serialize installed extension metadata: {error}"))?;
    std::fs::write(&temporary, serialized)
        .map_err(|error| format!("Could not write extension metadata: {error}"))?;
    if let Err(error) = std::fs::rename(&temporary, &path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("Could not commit extension metadata: {error}"));
    }
    Ok(())
}

fn validate_installation(
    root: &Path,
    package: &TrustedPackage,
    record: &InstalledExtension,
) -> bool {
    if record.id != package.item.id
        || record.version != package.item.version
        || !record
            .archive_sha256
            .eq_ignore_ascii_case(&package_fingerprint(package))
    {
        return false;
    }
    let path = PathBuf::from(&record.install_directory);
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    let Ok(path) = path.canonicalize() else {
        return false;
    };
    if path.parent() != Some(root.as_path())
        || path.file_name().and_then(|name| name.to_str()) != Some(package.item.id)
    {
        return false;
    }
    package.item.executables.iter().all(|executable| {
        let candidate = path.join(executable);
        candidate.is_file()
            && candidate
                .canonicalize()
                .is_ok_and(|candidate| candidate.starts_with(&path))
    })
}

fn package_fingerprint(package: &TrustedPackage) -> String {
    if package.artifacts.len() == 1 {
        return package.artifacts[0].sha256.to_string();
    }
    let mut digest = Sha256::new();
    for artifact in package.artifacts {
        digest.update(artifact.sha256.as_bytes());
        digest.update([0]);
    }
    digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn initialize_managed_path(app: &AppHandle) -> Result<(), String> {
    let root = extension_root(app)?;
    std::fs::create_dir_all(&root)
        .map_err(|error| format!("Could not create ACE extension directory: {error}"))?;
    cleanup_interrupted_installs(app, &root);
    let mut database = read_database(app)?;
    let mut migrated = false;
    for (id, record) in database.extensions.iter_mut() {
        if record.tools.is_empty() {
            if let Some(package) = package(id) {
                if validate_installation(&root, package, record) {
                    record.tools = declared_tools(package);
                    migrated = true;
                }
            }
        }
    }
    if migrated {
        write_database_at(&metadata_path(app)?, &database)?;
    }
    let managed = crate::tool_resolver::managed_path(app)?;
    // This changes only ACE's process environment. Its children inherit this value.
    unsafe { std::env::set_var("PATH", managed) };
    Ok(())
}

fn cleanup_interrupted_installs(app: &AppHandle, root: &Path) {
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with(".install-") && entry.path().is_dir() {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    if let Ok(cache) = download_cache(app) {
        if let Ok(entries) = std::fs::read_dir(cache) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if TRUSTED_PACKAGES.iter().any(|package| {
                    package
                        .artifacts
                        .iter()
                        .any(|artifact| name.starts_with(artifact.filename))
                }) && entry.path().is_file()
                {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

#[cfg(test)]
fn normalize_path(path: &Path) -> String {
    let text = path
        .to_string_lossy()
        .trim()
        .trim_matches('"')
        .trim_end_matches(['\\', '/'])
        .to_string();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

pub fn catalogue() -> Vec<ExtensionCatalogueItem> {
    TRUSTED_PACKAGES
        .iter()
        .map(|entry| public_item(&entry.item))
        .collect()
}

pub fn installed(app: &AppHandle) -> Result<Vec<InstalledExtension>, String> {
    let root = extension_root(app)?;
    let database = read_database(app)?;
    Ok(database
        .extensions
        .into_iter()
        .filter_map(|(id, record)| {
            package(&id)
                .filter(|package| validate_installation(&root, package, &record))
                .map(|_| record)
        })
        .collect())
}

fn emit_progress(app: &AppHandle, id: &str, phase: &str, downloaded: u64, total: Option<u64>) {
    let percent = total
        .filter(|total| *total > 0)
        .map(|total| ((downloaded.saturating_mul(100) / total).min(100)) as u8);
    let _ = app.emit(
        "ace:extension-progress",
        ExtensionProgress {
            id: id.to_string(),
            phase: phase.to_string(),
            downloaded_bytes: downloaded,
            total_bytes: total,
            percent,
        },
    );
}

fn emit_optional_progress(
    app: Option<&AppHandle>,
    id: &str,
    phase: &str,
    downloaded: u64,
    total: Option<u64>,
) {
    if let Some(app) = app {
        emit_progress(app, id, phase, downloaded, total);
    }
}

async fn download_artifact(
    app: Option<&AppHandle>,
    package_name: &str,
    id: &str,
    artifact: &TrustedArtifact,
    target: &Path,
) -> Result<(), String> {
    let trusted_source = [
        "https://nodejs.org/",
        "https://www.python.org/",
        "https://files.pythonhosted.org/",
    ]
    .iter()
    .any(|prefix| artifact.url.starts_with(prefix));
    if !trusted_source
        || artifact.sha256.len() != 64
        || !artifact.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
        || Path::new(artifact.filename)
            .file_name()
            .and_then(|name| name.to_str())
            != Some(artifact.filename)
    {
        return Err(format!(
            "The trusted artifact metadata for {package_name} is invalid."
        ));
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|error| format!("Could not initialize the extension downloader: {error}"))?;
    let mut response = client
        .get(artifact.url)
        .send()
        .await
        .map_err(|error| format!("Could not download {}: {error}", artifact.filename))?;
    if !response.status().is_success() {
        return Err(format!(
            "The official download server returned HTTP {}.",
            response.status()
        ));
    }
    let host_is_trusted = match response.url().host_str() {
        Some("nodejs.org") => artifact.url.starts_with("https://nodejs.org/"),
        Some("www.python.org") => artifact.url.starts_with("https://www.python.org/"),
        Some("files.pythonhosted.org") => {
            artifact.url.starts_with("https://files.pythonhosted.org/")
        }
        _ => false,
    };
    if response.url().scheme() != "https" || !host_is_trusted {
        return Err("The extension download resolved outside its trusted HTTPS source.".into());
    }
    let total = response.content_length();
    if total.is_some_and(|size| size > MAX_ARCHIVE_BYTES) {
        return Err("The extension package exceeds ACE's download size limit.".into());
    }
    let mut file = tokio::fs::File::create(target)
        .await
        .map_err(|error| format!("Could not create temporary extension download: {error}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    emit_optional_progress(app, id, "downloading", downloaded, total);
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("Extension download was interrupted: {error}"))?
    {
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > MAX_ARCHIVE_BYTES {
            return Err("The extension package exceeds ACE's download size limit.".into());
        }
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|error| format!("Could not save extension download: {error}"))?;
        emit_optional_progress(app, id, "downloading", downloaded, total);
    }
    file.flush()
        .await
        .map_err(|error| format!("Could not finish extension download: {error}"))?;
    drop(file);
    let actual = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if !actual.eq_ignore_ascii_case(artifact.sha256) {
        return Err(format!(
            "SHA-256 verification failed for {}.",
            artifact.filename
        ));
    }
    Ok(())
}

fn safe_archive_relative_path(name: &str, archive_root: &str) -> Result<Option<PathBuf>, String> {
    let path = Path::new(name);
    if path.is_absolute() {
        return Err(format!("Archive contains an absolute path: {name}"));
    }
    let mut components = path.components();
    let Some(Component::Normal(root)) = components.next() else {
        return Err(format!("Archive contains an invalid path: {name}"));
    };
    if root != archive_root {
        return Err(format!(
            "Archive contains an unexpected top-level path: {name}"
        ));
    }
    let mut relative = PathBuf::new();
    for component in components {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            _ => return Err(format!("Archive path traversal was rejected: {name}")),
        }
    }
    if relative.as_os_str().is_empty() {
        Ok(None)
    } else {
        Ok(Some(relative))
    }
}

fn safe_archive_path(name: &str, expected_root: Option<&str>) -> Result<Option<PathBuf>, String> {
    if let Some(expected_root) = expected_root {
        return safe_archive_relative_path(name, expected_root);
    }
    let path = Path::new(name);
    if path.is_absolute() {
        return Err(format!("Archive contains an absolute path: {name}"));
    }
    let mut relative = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            _ => return Err(format!("Archive path traversal was rejected: {name}")),
        }
    }
    if relative.as_os_str().is_empty() {
        Err(format!("Archive contains an invalid path: {name}"))
    } else {
        Ok(Some(relative))
    }
}

fn extract_zip(
    archive_path: &Path,
    staging: &Path,
    expected_root: Option<&str>,
) -> Result<(), String> {
    let file = std::fs::File::open(archive_path)
        .map_err(|error| format!("Could not open downloaded archive: {error}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| format!("Downloaded package is not a valid ZIP archive: {error}"))?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err("The extension archive contains too many entries.".into());
    }
    std::fs::create_dir_all(staging)
        .map_err(|error| format!("Could not create extension staging directory: {error}"))?;
    let mut extracted = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("Could not read extension archive entry: {error}"))?;
        let name = entry.name().map_err(|error| {
            format!("Extension archive contains an invalid UTF-8 path: {error}")
        })?;
        let Some(relative) = safe_archive_path(name.as_ref(), expected_root)? else {
            continue;
        };
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err("Symbolic links are not accepted in extension archives.".into());
        }
        let target = staging.join(&relative);
        if !target.starts_with(staging) {
            return Err("Archive extraction escaped its staging directory.".into());
        }
        if entry.is_dir() {
            std::fs::create_dir_all(&target)
                .map_err(|error| format!("Could not create extension directory: {error}"))?;
            continue;
        }
        extracted = extracted.saturating_add(entry.size());
        if extracted > MAX_EXTRACTED_BYTES {
            return Err("The extracted extension exceeds ACE's size limit.".into());
        }
        let parent = target
            .parent()
            .ok_or("Archive file has no parent directory.")?;
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create extension directory: {error}"))?;
        let mut output = std::fs::File::create(&target)
            .map_err(|error| format!("Could not create extracted extension file: {error}"))?;
        std::io::copy(&mut entry, &mut output)
            .map_err(|error| format!("Could not extract extension file: {error}"))?;
        output
            .flush()
            .map_err(|error| format!("Could not flush extracted extension file: {error}"))?;
    }
    Ok(())
}

fn installed_record(package: &TrustedPackage, destination: &Path) -> InstalledExtension {
    InstalledExtension {
        id: package.item.id.to_string(),
        version: package.item.version.to_string(),
        install_directory: destination.to_string_lossy().to_string(),
        executable_directories: package
            .item
            .executable_directories
            .iter()
            .map(|value| (*value).to_string())
            .collect(),
        executables: package
            .item
            .executables
            .iter()
            .map(|value| (*value).to_string())
            .collect(),
        tools: declared_tools(package),
        archive_sha256: package_fingerprint(package),
        installed_at: chrono_free_timestamp(),
    }
}

fn declared_tools(package: &TrustedPackage) -> Vec<ExtensionToolProvider> {
    package
        .tools
        .iter()
        .map(|tool| ExtensionToolProvider {
            id: tool.id.to_string(),
            kind: tool.kind.to_string(),
            languages: tool
                .languages
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
            executable: tool.executable.to_string(),
            arguments: tool
                .arguments
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
            executable_directories: tool
                .executable_directories
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
            environment: tool
                .environment
                .iter()
                .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                .collect(),
            working_directory: tool.working_directory.map(str::to_string),
        })
        .collect()
}

fn run_checked(program: &Path, args: &[&std::ffi::OsStr], label: &str) -> Result<String, String> {
    let output = std::process::Command::new(program)
        .args(args)
        .output()
        .map_err(|error| format!("Could not run {label}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "{label} failed ({}): {}{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn write_python_launcher(scripts: &Path, name: &str, module: &str) -> Result<(), String> {
    std::fs::create_dir_all(scripts)
        .map_err(|error| format!("Could not create Python Scripts directory: {error}"))?;
    let path = scripts.join(name);
    let contents =
        format!("@echo off\r\n\"%~dp0..\\python.exe\" -m {module} %*\r\nexit /b %ERRORLEVEL%\r\n");
    std::fs::write(path, contents)
        .map_err(|error| format!("Could not create managed {module} launcher: {error}"))
}

fn install_python_pack(
    package: &TrustedPackage,
    staging: &Path,
    downloaded: &[(TrustedArtifact, PathBuf)],
) -> Result<(), String> {
    let python = staging.join("python.exe");
    if !python.is_file() {
        return Err("The official CPython archive did not contain python.exe.".into());
    }
    let site_packages = staging.join("Lib").join("site-packages");
    let scripts = staging.join("Scripts");
    std::fs::create_dir_all(&site_packages)
        .map_err(|error| format!("Could not create Python site-packages: {error}"))?;
    std::fs::create_dir_all(&scripts)
        .map_err(|error| format!("Could not create Python Scripts directory: {error}"))?;

    let wheelhouse = staging.join(".wheelhouse");
    std::fs::create_dir_all(&wheelhouse)
        .map_err(|error| format!("Could not create verified Python wheelhouse: {error}"))?;
    for (artifact, source) in downloaded
        .iter()
        .filter(|(artifact, _)| artifact.requirement.is_some())
    {
        let target = wheelhouse.join(artifact.filename);
        std::fs::copy(source, &target).map_err(|error| {
            format!(
                "Could not stage verified wheel {}: {error}",
                artifact.filename
            )
        })?;
    }
    let requirements_path = staging.join(".ace-requirements.txt");
    let requirements = package
        .artifacts
        .iter()
        .filter_map(|artifact| {
            artifact.requirement.map(|requirement| {
                format!("{requirement} \\\n    --hash=sha256:{}\n", artifact.sha256)
            })
        })
        .collect::<String>();
    std::fs::write(&requirements_path, requirements)
        .map_err(|error| format!("Could not write the pinned Python dependency lock: {error}"))?;

    let install_output = std::process::Command::new(&python)
        .arg("-m")
        .arg("pip")
        .arg("install")
        .arg("--no-index")
        .arg("--only-binary=:all:")
        .arg("--require-hashes")
        .arg("--disable-pip-version-check")
        .arg("--find-links")
        .arg(&wheelhouse)
        .arg("--target")
        .arg(&site_packages)
        .arg("-r")
        .arg(&requirements_path)
        .output()
        .map_err(|error| format!("Could not install the verified Python tools: {error}"))?;
    if !install_output.status.success() {
        return Err(format!(
            "Installing the hash-locked Python tools failed: {}{}",
            String::from_utf8_lossy(&install_output.stdout),
            String::from_utf8_lossy(&install_output.stderr)
        ));
    }

    let ruff_payload = site_packages.join("bin").join("ruff.exe");
    if !ruff_payload.is_file() {
        return Err("The verified Ruff wheel did not contain its Windows executable.".into());
    }
    std::fs::copy(&ruff_payload, scripts.join("ruff.exe"))
        .map_err(|error| format!("Could not stage the Ruff executable: {error}"))?;
    write_python_launcher(&scripts, "pip.cmd", "pip")?;
    write_python_launcher(&scripts, "pylsp.cmd", "pylsp")?;
    let _ = std::fs::remove_dir_all(&wheelhouse);
    let _ = std::fs::remove_file(&requirements_path);

    run_checked(
        &python,
        &[std::ffi::OsStr::new("--version")],
        "CPython validation",
    )?;
    run_checked(
        &python,
        &[
            std::ffi::OsStr::new("-m"),
            std::ffi::OsStr::new("pip"),
            std::ffi::OsStr::new("--version"),
        ],
        "pip validation",
    )?;
    run_checked(
        &python,
        &[
            std::ffi::OsStr::new("-m"),
            std::ffi::OsStr::new("pylsp"),
            std::ffi::OsStr::new("--help"),
        ],
        "pylsp validation",
    )?;
    run_checked(
        &scripts.join("ruff.exe"),
        &[std::ffi::OsStr::new("--version")],
        "Ruff validation",
    )?;
    let debugpy = run_checked(
        &python,
        &[
            std::ffi::OsStr::new("-c"),
            std::ffi::OsStr::new("import debugpy; print(debugpy.__version__)"),
        ],
        "debugpy validation",
    )?;
    if !debugpy.starts_with("1.8.23") {
        return Err(format!(
            "Unexpected debugpy version was installed: {debugpy}"
        ));
    }
    Ok(())
}

fn chrono_free_timestamp() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs().to_string())
        .unwrap_or_else(|_| "0".into())
}

pub async fn install(app: &AppHandle, id: &str) -> Result<InstalledExtension, String> {
    let package = package(id).ok_or_else(|| format!("Unknown extension: {id}"))?;
    if !package
        .item
        .supported_platforms
        .contains(&current_platform())
    {
        return Err(format!(
            "{} is not supported on this platform.",
            package.item.name
        ));
    }
    let root = extension_root(app)?;
    let cache = download_cache(app)?;
    let metadata = metadata_path(app)?;
    install_into(Some(app), package, &root, &cache, &metadata).await
}

async fn install_into(
    app: Option<&AppHandle>,
    package: &TrustedPackage,
    root: &Path,
    cache: &Path,
    metadata: &Path,
) -> Result<InstalledExtension, String> {
    let id = package.item.id;
    let mut database = read_database_at(metadata)?;
    std::fs::create_dir_all(root)
        .map_err(|error| format!("Could not create extension directory: {error}"))?;
    if let Some(record) = database.extensions.get(id) {
        if validate_installation(root, package, record) {
            return Err(format!("{} is already installed.", package.item.name));
        }
        database.extensions.remove(id);
    }
    let destination = root.join(id);
    if destination.exists() {
        return Err(
            "An unregistered directory already exists at this extension's install path.".into(),
        );
    }
    std::fs::create_dir_all(cache)
        .map_err(|error| format!("Could not create download cache: {error}"))?;
    let suffix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let staging = root.join(format!(".install-{}-{suffix}", package.item.id));
    emit_optional_progress(app, id, "preparing", 0, None);
    let result = async {
        std::fs::create_dir_all(&staging)
            .map_err(|error| format!("Could not create extension staging directory: {error}"))?;
        let mut downloaded = Vec::with_capacity(package.artifacts.len());
        for artifact in package.artifacts {
            let artifact_path = cache.join(format!("{}-{suffix}", artifact.filename));
            download_artifact(app, package.item.name, id, artifact, &artifact_path).await?;
            downloaded.push((*artifact, artifact_path));
        }
        emit_optional_progress(app, id, "verifying", 0, None);
        match package.recipe {
            InstallRecipe::RootedZip { root } => {
                let (_, archive_path) = downloaded
                    .first()
                    .ok_or("The extension package has no archive artifact.")?;
                let archive_path = archive_path.clone();
                let staging_for_extract = staging.clone();
                tokio::task::spawn_blocking(move || {
                    extract_zip(&archive_path, &staging_for_extract, Some(root))
                })
                .await
                .map_err(|error| format!("Extension extraction task failed: {error}"))??;
            }
            InstallRecipe::PythonDevelopmentPack => {
                let runtime = downloaded
                    .iter()
                    .find(|(artifact, _)| artifact.filename == PYTHON_ARCHIVE)
                    .ok_or("The Python pack has no CPython runtime artifact.")?;
                let runtime_archive = runtime.1.clone();
                let staging_for_extract = staging.clone();
                tokio::task::spawn_blocking(move || {
                    extract_zip(&runtime_archive, &staging_for_extract, None)
                })
                .await
                .map_err(|error| format!("CPython extraction task failed: {error}"))??;
                emit_optional_progress(app, id, "installing-python-tools", 0, None);
                let package_copy = *package;
                let stage_copy = staging.clone();
                tokio::task::spawn_blocking(move || {
                    install_python_pack(&package_copy, &stage_copy, &downloaded)
                })
                .await
                .map_err(|error| format!("Python tool installation task failed: {error}"))??;
            }
        }
        if !package
            .item
            .executables
            .iter()
            .all(|name| staging.join(name).is_file())
        {
            return Err(format!(
                "The verified archive did not contain the expected executables for {}.",
                package.item.name
            ));
        }
        emit_optional_progress(app, id, "installing", 0, None);
        std::fs::rename(&staging, &destination)
            .map_err(|error| format!("Could not commit extension installation: {error}"))?;
        let record = installed_record(package, &destination);
        database.extensions.insert(id.to_string(), record.clone());
        if let Err(error) = write_database_at(metadata, &database) {
            let _ = std::fs::remove_dir_all(&destination);
            return Err(error);
        }
        Ok(record)
    }
    .await;
    if let Ok(entries) = std::fs::read_dir(cache) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if package
                .artifacts
                .iter()
                .any(|artifact| name == format!("{}-{suffix}", artifact.filename))
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    match &result {
        Ok(_) => emit_optional_progress(app, id, "installed-restart-required", 0, None),
        Err(_) => emit_optional_progress(app, id, "failed", 0, None),
    }
    result
}

pub fn uninstall(app: &AppHandle, id: &str) -> Result<(), String> {
    let package = package(id).ok_or_else(|| format!("Unknown extension: {id}"))?;
    let root = extension_root(app)?;
    let metadata = metadata_path(app)?;
    uninstall_from_paths(package, &root, &metadata)
}

fn uninstall_from_paths(
    package: &TrustedPackage,
    root: &Path,
    metadata: &Path,
) -> Result<(), String> {
    let id = package.item.id;
    let root_canonical = root
        .canonicalize()
        .map_err(|error| format!("Could not verify managed extension directory: {error}"))?;
    let mut database = read_database_at(metadata)?;
    let record = database
        .extensions
        .get(id)
        .ok_or_else(|| format!("{} is not installed.", package.item.name))?;
    let install_path = PathBuf::from(&record.install_directory);
    let canonical = install_path
        .canonicalize()
        .map_err(|error| format!("Could not verify extension installation: {error}"))?;
    if canonical.parent() != Some(root_canonical.as_path())
        || canonical.file_name().and_then(|name| name.to_str()) != Some(id)
    {
        return Err("Extension metadata points outside ACE's managed extension directory.".into());
    }
    std::fs::remove_dir_all(&canonical).map_err(|error| {
        format!(
            "Could not remove {} (it may still be in use): {error}",
            package.item.name
        )
    })?;
    database.extensions.remove(id);
    write_database_at(metadata, &database)
}

#[cfg(test)]
pub fn validate_archive_path_for_test(name: &str, root: &str) -> Result<Option<PathBuf>, String> {
    safe_archive_relative_path(name, root)
}

#[cfg(test)]
pub fn path_entries_for_test(inherited: &[PathBuf], extension_bins: &[PathBuf]) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut seen = Vec::<String>::new();
    for path in inherited.iter().chain(extension_bins) {
        let normalized = normalize_path(path);
        if !seen.iter().any(|existing| existing == &normalized) {
            seen.push(normalized);
            paths.push(path.clone());
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::{
        install_into, package, path_entries_for_test, uninstall_from_paths,
        validate_archive_path_for_test, validate_installation, InstalledExtension, NODE_ID,
        NODE_SHA256, NODE_VERSION, PYTHON_ID, PYTHON_VERSION,
    };
    use std::path::PathBuf;
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    async fn send_lsp_message(stdin: &mut tokio::process::ChildStdin, message: serde_json::Value) {
        let body = serde_json::to_vec(&message).unwrap();
        stdin
            .write_all(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes())
            .await
            .unwrap();
        stdin.write_all(&body).await.unwrap();
        stdin.flush().await.unwrap();
    }

    async fn read_lsp_message(
        stdout: &mut BufReader<tokio::process::ChildStdout>,
    ) -> serde_json::Value {
        let mut content_length = None;
        loop {
            let mut line = String::new();
            assert!(
                stdout.read_line(&mut line).await.unwrap() > 0,
                "pylsp closed stdout"
            );
            if line == "\r\n" || line == "\n" {
                break;
            }
            if let Some(value) = line.strip_prefix("Content-Length:") {
                content_length = Some(value.trim().parse::<usize>().unwrap());
            }
        }
        let length = content_length.expect("pylsp response has Content-Length");
        let mut body = vec![0; length];
        stdout.read_exact(&mut body).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    async fn wait_lsp_response(
        stdin: &mut tokio::process::ChildStdin,
        stdout: &mut BufReader<tokio::process::ChildStdout>,
        request_id: u64,
    ) -> (serde_json::Value, bool) {
        let mut saw_python_diagnostic = false;
        loop {
            let message =
                tokio::time::timeout(std::time::Duration::from_secs(30), read_lsp_message(stdout))
                    .await
                    .expect("pylsp response timed out");
            if message.get("method").and_then(|method| method.as_str())
                == Some("textDocument/publishDiagnostics")
            {
                saw_python_diagnostic |= message
                    .pointer("/params/diagnostics")
                    .and_then(|diagnostics| diagnostics.as_array())
                    .is_some_and(|diagnostics| {
                        diagnostics.iter().any(|diagnostic| {
                            diagnostic
                                .get("message")
                                .and_then(|message| message.as_str())
                                .is_some_and(|message| message.contains("missing_name"))
                        })
                    });
            }
            if let Some(method) = message.get("method").and_then(|method| method.as_str()) {
                let response = match method {
                    "workspace/configuration" => {
                        let items = message
                            .pointer("/params/items")
                            .and_then(|items| items.as_array())
                            .cloned()
                            .unwrap_or_default();
                        Some(serde_json::Value::Array(
                            items
                                .iter()
                                .map(|item| match item.get("section").and_then(|value| value.as_str()) {
                                    Some("pylsp") => serde_json::json!({"plugins": {"ruff": {"enabled": true, "formatEnabled": true, "executable": "ruff"}}}),
                                    Some("pylsp.plugins.ruff") => serde_json::json!({"enabled": true, "formatEnabled": true, "executable": "ruff"}),
                                    _ => serde_json::Value::Null,
                                })
                                .collect(),
                        ))
                    }
                    "workspace/workspaceFolders" => Some(serde_json::json!([])),
                    "client/registerCapability" | "window/workDoneProgress/create" => {
                        Some(serde_json::Value::Null)
                    }
                    _ => None,
                };
                if let Some(result) = response {
                    send_lsp_message(
                        stdin,
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": message.get("id").cloned().unwrap_or(serde_json::Value::Null),
                            "result": result
                        }),
                    )
                    .await;
                    continue;
                }
            }
            if message.get("id").and_then(|id| id.as_u64()) == Some(request_id) {
                return (message, saw_python_diagnostic);
            }
        }
    }

    #[test]
    fn archive_paths_reject_parent_and_absolute_traversal() {
        assert!(validate_archive_path_for_test("node/../../outside.exe", "node").is_err());
        assert!(validate_archive_path_for_test("C:/outside.exe", "node").is_err());
    }

    #[test]
    fn archive_paths_must_use_the_expected_package_root() {
        assert!(validate_archive_path_for_test("other/node.exe", "node").is_err());
        assert_eq!(
            validate_archive_path_for_test("node/node.exe", "node").unwrap(),
            Some(PathBuf::from("node.exe"))
        );
    }

    #[test]
    fn managed_path_preserves_inherited_order_and_deduplicates() {
        let inherited = vec![
            PathBuf::from("C:/Windows/System32"),
            PathBuf::from("C:/Tools"),
        ];
        let extensions = vec![
            PathBuf::from("C:/tools"),
            PathBuf::from("C:/ACE/extensions/node"),
        ];
        let paths = path_entries_for_test(&inherited, &extensions);
        assert_eq!(
            paths,
            vec![
                PathBuf::from("C:/Windows/System32"),
                PathBuf::from("C:/Tools"),
                PathBuf::from("C:/ACE/extensions/node")
            ]
        );
    }

    #[test]
    fn python_package_has_hash_pinned_wheels_for_every_tool_dependency() {
        let package = package(PYTHON_ID).unwrap();
        assert!(package.artifacts.len() > 20);
        assert!(package.artifacts.iter().all(|artifact| {
            artifact.sha256.len() == 64
                && artifact.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
                && artifact.url.starts_with("https://")
        }));
        assert!(package
            .artifacts
            .iter()
            .filter(|artifact| artifact.filename.ends_with(".whl"))
            .all(|artifact| artifact.requirement.is_some()));
        assert!(package.item.executables.contains(&"Scripts/pylsp.cmd"));
        assert!(package.item.executables.contains(&"Scripts/ruff.exe"));
    }

    #[test]
    fn legacy_installed_metadata_deserializes_without_tool_provider_fields() {
        let legacy = serde_json::json!({
            "id": NODE_ID,
            "version": NODE_VERSION,
            "installDirectory": "C:/extensions/realitystudios.node",
            "executableDirectories": ["."],
            "executables": ["node.exe", "npm.cmd", "npx.cmd"],
            "archiveSha256": NODE_SHA256,
            "installedAt": "1"
        });
        let record: InstalledExtension = serde_json::from_value(legacy).unwrap();
        assert!(record.tools.is_empty());
    }

    #[test]
    fn catalogue_declares_the_actual_python_launcher_and_node_typescript_runner() {
        let python = package(PYTHON_ID).unwrap();
        assert_eq!(python.tools[0].executable, "python.exe");
        assert_eq!(python.tools[0].arguments, &["-m", "pylsp"]);
        assert_eq!(python.tools[0].kind, "language-server");
        let node = package(NODE_ID).unwrap();
        let ts = node
            .tools
            .iter()
            .find(|tool| tool.id == "node-typescript-runner")
            .unwrap();
        assert_eq!(ts.executable, "node.exe");
        assert_eq!(ts.arguments, &["--experimental-strip-types"]);
    }

    #[tokio::test]
    #[ignore = "Downloads and executes the pinned official Node.js archive; run explicitly for integration verification."]
    async fn real_node_package_installs_runs_and_uninstalls() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir()
            .join(format!("ace extension test-{nonce}"))
            .join("extensions");
        let cache = root.parent().unwrap().join("cache").join("downloads");
        let metadata = root
            .parent()
            .unwrap()
            .join("metadata")
            .join("installed.json");
        let package = package(NODE_ID).unwrap();
        let record = install_into(None, package, &root, &cache, &metadata)
            .await
            .unwrap();
        assert!(validate_installation(&root, package, &record));
        let typescript = record
            .tools
            .iter()
            .find(|tool| tool.id == "node-typescript-runner")
            .unwrap();
        assert_eq!(typescript.executable, "node.exe");
        let output = std::process::Command::new(root.join(NODE_ID).join("node.exe"))
            .arg("--version")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            package.item.version
        );
        let tool_root = root.join(NODE_ID);
        for shim in ["npm.cmd", "npx.cmd"] {
            let output = crate::tool_resolver::command_for_executable(
                &tool_root.join(shim),
                &["--version".into()],
            )
            .unwrap()
            .output()
            .await
            .unwrap();
            assert!(
                output.status.success(),
                "{shim}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(!String::from_utf8_lossy(&output.stdout).trim().is_empty());
        }
        let source = root.parent().unwrap().join("hello.ts");
        std::fs::write(
            &source,
            "const greeting: string = 'offline TypeScript'; console.log(greeting);",
        )
        .unwrap();
        let output = std::process::Command::new(tool_root.join("node.exe"))
            .arg("--experimental-strip-types")
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "offline TypeScript"
        );
        std::fs::remove_file(source).unwrap();
        let path_lookup = std::process::Command::new("node")
            .env("PATH", root.join(NODE_ID))
            .arg("--version")
            .output()
            .unwrap();
        assert!(
            path_lookup.status.success(),
            "{}",
            String::from_utf8_lossy(&path_lookup.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&path_lookup.stdout).trim(),
            package.item.version
        );
        uninstall_from_paths(package, &root, &metadata).unwrap();
        assert!(!root.join(NODE_ID).exists());
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[tokio::test]
    #[ignore = "Downloads and executes the pinned CPython and PyPI wheel lock; run explicitly for Windows integration verification."]
    async fn real_python_pack_installs_runs_and_uninstalls() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp = std::env::temp_dir().join(format!("ace-python-extension-test-{nonce}"));
        let root = temp.join("extensions");
        let cache = temp.join("cache").join("downloads");
        let metadata = temp.join("metadata").join("installed.json");
        let package = package(PYTHON_ID).unwrap();
        let record = install_into(None, package, &root, &cache, &metadata)
            .await
            .unwrap();
        assert!(validate_installation(&root, package, &record));

        let python = root.join(PYTHON_ID).join("python.exe");
        let version = std::process::Command::new(&python)
            .arg("--version")
            .output()
            .unwrap();
        assert!(version.status.success());
        assert!(String::from_utf8_lossy(&version.stdout).contains(PYTHON_VERSION));
        let pip = std::process::Command::new(&python)
            .args(["-m", "pip", "--version"])
            .output()
            .unwrap();
        assert!(
            pip.status.success(),
            "{}",
            String::from_utf8_lossy(&pip.stderr)
        );

        let scripts = root.join(PYTHON_ID).join("Scripts");
        for (script_name, args) in [("pip.cmd", "--version"), ("pylsp.cmd", "--help")] {
            let command_line = format!("{script_name} {args}");
            let output = std::process::Command::new("cmd.exe")
                .args(["/D", "/C", &command_line])
                .current_dir(&scripts)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}: {}{}",
                script_name,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        let ruff = std::process::Command::new(scripts.join("ruff.exe"))
            .arg("--version")
            .output()
            .unwrap();
        assert!(ruff.status.success());
        assert!(String::from_utf8_lossy(&ruff.stdout).contains("0.17.8"));
        let ruff_project = temp.join("ruff-project");
        std::fs::create_dir_all(&ruff_project).unwrap();
        let ruff_source = ruff_project.join("format_fixture.py");
        std::fs::write(&ruff_source, "value=  1\nprint( value )\n").unwrap();
        let lint = std::process::Command::new(scripts.join("ruff.exe"))
            .arg("check")
            .arg(&ruff_project)
            .output()
            .unwrap();
        assert!(
            lint.status.success(),
            "{}{}",
            String::from_utf8_lossy(&lint.stdout),
            String::from_utf8_lossy(&lint.stderr)
        );
        let format = std::process::Command::new(scripts.join("ruff.exe"))
            .arg("format")
            .arg(&ruff_project)
            .output()
            .unwrap();
        assert!(
            format.status.success(),
            "{}{}",
            String::from_utf8_lossy(&format.stdout),
            String::from_utf8_lossy(&format.stderr)
        );
        assert_eq!(
            std::fs::read_to_string(&ruff_source).unwrap(),
            "value = 1\nprint(value)\n"
        );
        let debugpy = std::process::Command::new(&python)
            .args(["-m", "debugpy", "--version"])
            .output()
            .unwrap();
        assert!(debugpy.status.success());
        assert!(String::from_utf8_lossy(&debugpy.stdout).contains("1.8.23"));

        let workspace = temp.join("lsp-workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        let source = workspace.join("lsp_fixture.py");
        let source_text = "import os\n\ndef target():\n    return 1\n\nprint(missing_name)\nos.path.join('a', 'b')\ntarget()\n";
        std::fs::write(&source, source_text).unwrap();
        let file_uri = format!("file:///{}", source.to_string_lossy().replace('\\', "/"));
        let root_uri = format!("file:///{}", workspace.to_string_lossy().replace('\\', "/"));
        let mut server = tokio::process::Command::new(&python)
            .args(["-m", "pylsp"])
            .current_dir(&workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .env(
                "PATH",
                std::env::join_paths(
                    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                        .chain([scripts.clone()]),
                )
                .unwrap(),
            )
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut server_stdin = server.stdin.take().unwrap();
        let mut server_stdout = BufReader::new(server.stdout.take().unwrap());
        send_lsp_message(
            &mut server_stdin,
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "processId": null,
                    "rootUri": root_uri,
                    "workspaceFolders": [{"uri": root_uri, "name": "python-test"}],
                    "capabilities": {
                        "general": {"positionEncodings": ["utf-16"]},
                        "textDocument": {
                            "synchronization": {"dynamicRegistration": false, "didSave": false},
                            "completion": {"completionItem": {"snippetSupport": false, "documentationFormat": ["markdown", "plaintext"]}},
                            "hover": {"contentFormat": ["markdown", "plaintext"]},
                            "publishDiagnostics": {"relatedInformation": true},
                            "definition": {},
                            "references": {},
                            "signatureHelp": {"signatureInformation": {"documentationFormat": ["markdown", "plaintext"], "parameterInformation": {"labelOffsetSupport": false}}}
                        },
                        "workspace": {
                            "workspaceFolders": true,
                            "configuration": true,
                            "applyEdit": true
                        }
                    },
                    "initializationOptions": {
                        "pylsp": {"plugins": {"ruff": {"enabled": true, "formatEnabled": true, "executable": "ruff"}}}
                    }
                }
            }),
        )
        .await;
        let (initialized, _) = wait_lsp_response(&mut server_stdin, &mut server_stdout, 1).await;
        assert!(initialized
            .pointer("/result/capabilities/completionProvider")
            .is_some());
        send_lsp_message(
            &mut server_stdin,
            serde_json::json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
        )
        .await;
        send_lsp_message(
            &mut server_stdin,
            serde_json::json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didOpen",
                "params": {"textDocument": {"uri": file_uri, "languageId": "python", "version": 1, "text": source_text}}
            }),
        )
        .await;
        send_lsp_message(
            &mut server_stdin,
            serde_json::json!({
                "jsonrpc": "2.0", "id": 2, "method": "textDocument/completion",
                "params": {"textDocument": {"uri": file_uri}, "position": {"line": 6, "character": 8}}
            }),
        )
        .await;
        let (completion, mut saw_diagnostic) =
            wait_lsp_response(&mut server_stdin, &mut server_stdout, 2).await;
        let completion_items = completion
            .pointer("/result/items")
            .and_then(|items| items.as_array())
            .or_else(|| completion.get("result").and_then(|items| items.as_array()));
        assert!(completion_items.is_some_and(|items| !items.is_empty()));
        send_lsp_message(
            &mut server_stdin,
            serde_json::json!({
                "jsonrpc": "2.0", "id": 3, "method": "textDocument/definition",
                "params": {"textDocument": {"uri": file_uri}, "position": {"line": 7, "character": 2}}
            }),
        )
        .await;
        let (definition, diagnostics) =
            wait_lsp_response(&mut server_stdin, &mut server_stdout, 3).await;
        saw_diagnostic |= diagnostics;
        assert!(definition.get("result").is_some_and(|result| {
            result
                .as_array()
                .is_some_and(|locations| !locations.is_empty())
                || result.get("uri").is_some()
        }));
        assert!(
            saw_diagnostic,
            "Ruff did not report the unresolved Python name"
        );
        send_lsp_message(
            &mut server_stdin,
            serde_json::json!({
                "jsonrpc": "2.0", "id": 4, "method": "textDocument/hover",
                "params": {"textDocument": {"uri": file_uri}, "position": {"line": 2, "character": 5}}
            }),
        )
        .await;
        let (hover, _) = wait_lsp_response(&mut server_stdin, &mut server_stdout, 4).await;
        assert!(hover.get("result").is_some_and(|result| !result.is_null()));
        send_lsp_message(
            &mut server_stdin,
            serde_json::json!({
                "jsonrpc": "2.0", "id": 5, "method": "textDocument/references",
                "params": {"textDocument": {"uri": file_uri}, "position": {"line": 2, "character": 5}, "context": {"includeDeclaration": true}}
            }),
        )
        .await;
        let (references, _) = wait_lsp_response(&mut server_stdin, &mut server_stdout, 5).await;
        assert!(references
            .get("result")
            .and_then(|result| result.as_array())
            .is_some_and(|locations| locations.len() >= 2));
        send_lsp_message(
            &mut server_stdin,
            serde_json::json!({
                "jsonrpc": "2.0", "id": 6, "method": "textDocument/formatting",
                "params": {"textDocument": {"uri": file_uri}, "options": {"tabSize": 4, "insertSpaces": true}}
            }),
        )
        .await;
        let (formatting, _) = wait_lsp_response(&mut server_stdin, &mut server_stdout, 6).await;
        assert!(formatting
            .get("result")
            .and_then(|result| result.as_array())
            .is_some_and(|edits| !edits.is_empty()));
        send_lsp_message(
            &mut server_stdin,
            serde_json::json!({"jsonrpc": "2.0", "id": 7, "method": "shutdown", "params": null}),
        )
        .await;
        let _ = wait_lsp_response(&mut server_stdin, &mut server_stdout, 7).await;
        send_lsp_message(
            &mut server_stdin,
            serde_json::json!({"jsonrpc": "2.0", "method": "exit", "params": null}),
        )
        .await;
        let _ = tokio::time::timeout(std::time::Duration::from_secs(10), server.wait()).await;

        let script = temp.join("hello.py");
        std::fs::write(&script, "print('ACE Python runtime works')\n").unwrap();
        let run = std::process::Command::new(&python)
            .arg(&script)
            .output()
            .unwrap();
        assert!(run.status.success());
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            "ACE Python runtime works"
        );
        std::fs::write(&script, "raise RuntimeError('ACE Python error fixture')\n").unwrap();
        let failed_run = std::process::Command::new(&python)
            .arg(&script)
            .output()
            .unwrap();
        assert!(!failed_run.status.success());
        assert!(String::from_utf8_lossy(&failed_run.stderr).contains("ACE Python error fixture"));

        let install_requests = std::process::Command::new(&python)
            .args([
                "-m",
                "pip",
                "install",
                "--only-binary=:all:",
                "--disable-pip-version-check",
                "requests==2.32.5",
            ])
            .output()
            .unwrap();
        assert!(
            install_requests.status.success(),
            "{}{}",
            String::from_utf8_lossy(&install_requests.stdout),
            String::from_utf8_lossy(&install_requests.stderr)
        );
        let requests = std::process::Command::new(&python)
            .args(["-c", "import requests; print(requests.__version__)"])
            .output()
            .unwrap();
        assert!(requests.status.success());

        let user_project = temp.join("user-project");
        std::fs::create_dir_all(&user_project).unwrap();
        let sentinel = user_project.join("keep.txt");
        std::fs::write(&sentinel, "keep").unwrap();
        uninstall_from_paths(package, &root, &metadata).unwrap();
        assert!(!root.join(PYTHON_ID).exists());
        assert!(sentinel.is_file());
        let _ = std::fs::remove_dir_all(temp);
    }
}
