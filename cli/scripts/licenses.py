"""Refresh THIRD_PARTY_NOTICES.md from a populated Cargo cache, using Python 3.9+.

Run python3 scripts/licenses.py from the project root after updating Cargo.lock.
Cargo only reads metadata and dependency trees. No binaries are compiled or run.
"""

import json
import re
import subprocess
from collections import defaultdict
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
TARGETS = {
    "Linux x64": "x86_64-unknown-linux-gnu",
    "Windows x64": "x86_64-pc-windows-msvc",
    "macOS x64": "x86_64-apple-darwin",
    "macOS arm64": "aarch64-apple-darwin",
}
NOTICE_PREFIXES = ("license", "licence", "copyright", "copying", "notice", "unlicense")
ISC_PACKAGES = {"ring", "rustls-webpki", "untrusted"}
ISC_SOURCE_EXTENSIONS = {".rs", ".h", ".c", ".inl", ".S", ".pl"}
ISC_PERMISSION = "Permission to use, copy, modify, and/or distribute this software"
HEADER_CHARS = 2048

NESTED_NOTICES = {
    "regex-syntax": ["src/unicode_tables/LICENSE-UNICODE"],
    "ring": [
        "src/polyfill/once_cell/LICENSE-APACHE",
        "src/polyfill/once_cell/LICENSE-MIT",
        "third_party/fiat/LICENSE",
    ],
    "tracing-core": ["src/spin/LICENSE"],
    "ureq": ["src/chunked/LICENSE-APACHE", "src/chunked/LICENSE-MIT"],
    "openssl-src": ["openssl/external/perl/Text-Template-1.56/LICENSE"],
}


def cargo(command, *args):
    return subprocess.check_output(
        ["cargo", command, "--locked", "--offline", "--color", "never", *args],
        cwd=ROOT,
        encoding="utf-8",
    )


def target_dependencies(target):
    tree = cargo(
        "tree",
        "--target", target,
        "--edges", "normal,build",
        "--prefix", "none",
        "--format", "{p}",
    )

    for line in tree.splitlines():
        if not line:
            continue

        name, version, *_ = line.split()
        yield name, version.removeprefix("v")


def dependency_graph():
    metadata = json.loads(cargo("metadata", "--format-version", "1"))
    root_id = metadata["resolve"]["root"]
    packages = {(p["name"], p["version"]): p for p in metadata["packages"]}

    graph = defaultdict(list)
    for label, target in TARGETS.items():
        for key in target_dependencies(target):
            package = packages[key]
            if package["id"] == root_id:
                continue
            if package["source"] != CRATES_IO:
                name, version = key
                raise ValueError(f"Review source and license for {name} v{version}")

            if label not in graph[key]:
                graph[key].append(label)

    return [(packages[key], graph[key]) for key in sorted(graph)]


def crate_source(package):
    name = package["name"]
    version = package["version"]
    url = f"https://static.crates.io/crates/{name}/{name}-{version}.crate"
    return f"[{name} {version}]({url})"


def source_dir(package):
    return Path(package["manifest_path"]).parent


def read(path):
    text = path.read_text(encoding="utf-8-sig")
    if not text.strip():
        raise ValueError(f"Empty notice in {path.name}")

    lines = (line.rstrip() for line in text.splitlines())
    return "\n".join(lines).strip("\n")


def notice_files(package):
    root = source_dir(package)
    paths = {
        path.name
        for path in root.iterdir()
        if path.is_file() and path.name.lower().startswith(NOTICE_PREFIXES)
    }

    if package["license_file"]:
        license_file = Path(package["license_file"]).relative_to(root)
        paths.add(license_file.as_posix())
    paths.update(NESTED_NOTICES.get(package["name"], []))

    if not paths or not package["license"]:
        raise ValueError(f"Review missing license information for {package['name']}")

    return sorted(paths)


def block(text):
    return f"~~~~text\n{text}\n~~~~"


def isc_copyrights(root):
    # These libraries carry file-level notices with additional authors.
    for folder in ("src", "crypto", "include"):
        for path in (root / folder).rglob("*"):
            if path.suffix not in ISC_SOURCE_EXTENSIONS:
                continue

            with path.open(encoding="utf-8") as source:
                prefix = source.read(HEADER_CHARS)

            header, found, _ = prefix.partition(ISC_PERMISSION)
            if found:
                yield from re.findall(r"^[ */#]*(Copyright .*)$", header, re.MULTILINE)


def isc_notices(packages):
    copyrights = set()
    for package, _ in packages:
        if package["name"] in ISC_PACKAGES:
            copyrights.update(isc_copyrights(source_dir(package)))

    ring = next(package for package, _ in packages if package["name"] == "ring")
    license_text = read(source_dir(ring) / "LICENSE-other-bits")
    _, terms = license_text.split("\n\n", 1)
    if not copyrights or not terms.startswith(ISC_PERMISSION):
        raise ValueError("Review the file-level ISC notices")

    credits = "\n".join(sorted(copyrights))
    return block(f"{credits}\n\n{terms}")


def sqlcipher_package(packages):
    # Ignore the wasm-only entry in Cargo.lock. All release targets must
    # resolve to the same native package.
    native = [
        package
        for package, targets in packages
        if package["name"] == "sqlcipher-src" and len(targets) == len(TARGETS)
    ]
    if len(native) != 1:
        raise ValueError("Review native SQLCipher versions for the release targets")

    return native[0]


def sqlite_blessing(sources):
    start = sources.index("** The author disclaims copyright to this source code.")
    end = sources.index("\n**\n***", start)
    comment = sources[start:end].splitlines()
    return "\n".join(line.removeprefix("**").removeprefix(" ") for line in comment)


def sqlcipher_notices(sqlite):
    sqlcipher = source_dir(sqlite) / "sqlcipher"
    sources = (sqlcipher / "sqlcipher.c").read_text(encoding="utf-8")
    version = re.search(r"#define CIPHER_VERSION_NUMBER ([\d.]+)", sources)[1]
    base = re.search(r'#define SQLITE_VERSION\s+"([\d.]+)"', sources)[1]

    credits = re.findall(r"^\*\* (Copyright .*ZETETIC LLC)$", sources, re.MULTILINE)
    owners = sorted(set(credits))
    if not owners or "#define CIPHER_VERSION_BUILD community" not in sources:
        raise ValueError("Review the SQLCipher edition and attribution in sqlcipher.c")

    blessing = sqlite_blessing(sources)
    license_text = read(sqlcipher / "LICENSE-sqlcipher")
    optional_provider = read(sqlcipher / "LICENSE-libtomcrypt")

    return [
        f"## SQLCipher Community Edition {version}",
        f"All four targets use SQLCipher from {crate_source(sqlite)}. "
        f"It includes [SQLite {base}](https://sqlite.org/copyright.html), released into the public domain.",
        block(blessing),
        "Attributions in the bundled `sqlcipher/sqlcipher.c`",
        block("\n".join(owners)),
        "License from `sqlcipher/LICENSE-sqlcipher`",
        block(license_text),
        "The source archive also ships an optional LibTomCrypt provider. "
        "The four native targets use the providers described below. "
        "The following notice comes from `sqlcipher/LICENSE-libtomcrypt`.",
        block(optional_provider),
    ]


def openssl_notices(openssl):
    dist = source_dir(openssl) / "openssl"
    fields = read(dist / "VERSION.dat").splitlines()
    release = dict(line.split("=", 1) for line in fields if "=" in line)
    version = ".".join(release[field] for field in ("MAJOR", "MINOR", "PATCH"))

    sources = read(dist / "crypto/cryptlib.c")
    header = sources.partition("*/")[0]
    authors = [line.lstrip(" *") for line in header.splitlines() if "Copyright" in line]
    if not authors:
        raise ValueError("Review the OpenSSL attribution")

    license_text = read(dist / "LICENSE.txt")
    return [
        f"## OpenSSL {version}",
        f"The Linux and Windows packages use the OpenSSL sources in {crate_source(openssl)} "
        "for SQLCipher. The macOS packages use Apple’s system cryptography provider. "
        "The separate Text::Template notice in the index covers a Perl build tool in the OpenSSL source archive.",
        block("\n".join(authors)),
        "Apache License 2.0 from `openssl/LICENSE.txt`",
        block(license_text),
    ]


def native_notices(packages):
    sqlcipher = sqlcipher_package(packages)
    by_name = {package["name"]: package for package, _ in packages}
    openssl = by_name["openssl-src"]

    return [
        *sqlcipher_notices(sqlcipher),
        *openssl_notices(openssl),
        "## Additional ISC notices",
        "Source files in ring, rustls-webpki and untrusted carry the following copyright notices.",
        isc_notices(packages),
    ]


def package_index(packages):
    notices = {}
    rows = []
    for package, platforms in packages:
        root = source_dir(package)
        references = []
        for path in notice_files(package):
            text = read(root / path)

            # Share an index entry only when the notices have identical text.
            if text not in notices:
                notices[text] = (len(notices) + 1, [])

            index, owners = notices[text]
            owners.append(f"`{package['name']} {package['version']} / {path}`")
            references.append(f"[{index}](#notice-{index})")

        targets = "All" if len(platforms) == len(TARGETS) else ", ".join(platforms)
        refs = ", ".join(references)
        rows.append(f"| {crate_source(package)} | {package['license']} | {targets} | {refs} |")

    headings = "| Package and source | Declared license | Target | Notices |\n| --- | --- | --- | --- |"
    table = "\n".join([headings, *rows])
    return table, notices


def generate():
    packages = dependency_graph()
    table, notices = package_index(packages)
    mpl = [crate_source(p) for p, _ in packages if p["license"] == "MPL-2.0"]

    sections = [
        "# Third-party notices",
        "lcommit-recap includes third-party software. Each component retains its own license terms. "
        "The project’s MIT license is in the accompanying LICENSE file.",
        "## Source and coverage",
        "The index covers normal and build dependencies in the locked Cargo trees for "
        "Linux x64, Windows x64, macOS x64 and macOS arm64. The trees include build tools and "
        "procedural macros. Each package name links to its versioned source archive on crates.io.",
    ]
    if mpl:
        sections.append(
            "Unmodified source under the Mozilla Public License 2.0 is available for "
            + ", ".join(mpl) + ". The index links to the full license text below."
        )

    sections.extend(native_notices(packages))
    sections.extend(["## Cargo package index", table])

    for text, (index, owners) in notices.items():
        sections.extend([f"### Notice {index}", ", ".join(owners), block(text)])

    return "\n\n".join(sections) + "\n"


if __name__ == "__main__":
    output = ROOT / "THIRD_PARTY_NOTICES.md"
    document = generate()
    output.write_bytes(document.encode("utf-8"))
